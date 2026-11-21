//! Provisioning: a Workshop mod added to the mod list by its link or id (`conan-mods.md`, A4.3
//! opening). Steam confirms it first (found, and an item of Conan's app); nothing is added when
//! Steam can't be reached. Already downloaded: its line is added as any edit is. Not yet, while
//! the server is stopped: the install's own SteamCMD downloads it now (one at a time, detached,
//! on record before it runs), and its line is written once the item's manifest shows the
//! content Steam named. Not yet, while the server runs: it waits for the next start's update
//! stage (`refitting`), which downloads it and adds its line before the spawn.

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::{Watchkeeper, ledger_fine, new_op_id, refusal};
use crate::calendar::Ticks;
use crate::docket;
use crate::ledger::{Fetch, Ledger};
use crate::protocol::{AddWorkshopModParams, WorkshopModAdded, code};
use crate::refit::Plan;
use crate::workshop;

type Answer<T> = std::result::Result<T, WireError>;

impl Watchkeeper {
    pub(super) fn add_workshop_mod(&mut self, params: AddWorkshopModParams) -> Answer<WorkshopModAdded> {
        let current = ledger_fine(&self.ledger).map_err(refusal)?.clone();
        let id = workshop::id_in(&params.link).ok_or_else(|| {
            WireError::new(code::MODLIST_LINE_REFUSED, format!("{} isn't a Workshop item's link or id", params.link.trim())).with("why", "not_a_workshop_item")
        })?;
        let listing = crate::modlist::listing(&self.install).map_err(|error| error.wire().clone())?;
        let listed = listing.entries.iter().any(|entry| crate::modlist::kind(&entry.path) == crate::modlist::Kind::Workshop(id.clone()));
        let waiting = docket::workshop_adds(&self.quarters).map_err(|error| error.wire().clone())?;
        if listed || waiting.contains(&id) || current.fetch.as_ref().is_some_and(|fetch| fetch.id == id) {
            return Err(WireError::new(code::MODLIST_LINE_REFUSED, format!("Workshop item {id} is already on the list")).with("why", "twice").with("line", &id));
        }
        // Steam confirms it, or nothing is added (decision 23).
        let item = workshop::published(std::slice::from_ref(&id)).map_err(|error| error.wire().clone())?.pop().ok_or_else(|| {
            WireError::new(code::WORKSHOP_ITEM_MISSING, format!("Steam didn't answer for Workshop item {id}"))
        })?;
        let Some(content) = item.content.clone().filter(|_| item.app == Some(workshop::CONAN_APP)) else {
            let why = if item.content.is_none() { "Steam has no such Workshop item" } else { "it isn't a Conan Exiles mod" };
            return Err(WireError::new(code::WORKSHOP_ITEM_MISSING, format!("Workshop item {id} can't be added: {why}")).with("id", &id));
        };
        // Already here: added as any edit is, now or at the next stop.
        if let Some(pak) = crate::papers::content_pak(&self.install, &id).map_err(|error| error.wire().clone())? {
            let mut paths: Vec<String> = listing.entries.iter().map(|entry| entry.path.display().to_string()).collect();
            paths.push(pak.display().to_string());
            let set = self.set_mod_list(crate::protocol::SetModListParams { base: listing.base, paths })?;
            return Ok(WorkshopModAdded { id, title: item.title, downloading: false, written: set.written });
        }
        if self.may_write_server_files().is_err() {
            let mut waiting = waiting;
            waiting.push(id.clone());
            docket::keep_workshop_adds(&self.quarters, &waiting).map_err(|error| error.wire().clone())?;
            self.record("workshop_mod_queued", json!({"id": id, "title": item.title}));
            return Ok(WorkshopModAdded { id, title: item.title, downloading: false, written: false });
        }
        if self.check_running() {
            return Err(WireError::new(code::STEAMCMD_BUSY, "SteamCMD is checking for updates; add the mod again once it's done"));
        }
        let fetch = Fetch { op_id: new_op_id("fetch"), requested_at: Ticks::now().to_string(), id: id.clone(), content, title: item.title.clone(), steamcmd: None };
        // On record before SteamCMD exists (§4.6).
        self.keep(Ledger { fetch: Some(Box::new(fetch.clone())), ..current.clone() }).map_err(|error| error.wire().clone())?;
        let plan = Plan { server: None, workshop: vec![id.clone()], expected: Vec::new(), found: true, warnings: Vec::new() };
        match self.launch_steamcmd(&plan) {
            Ok((identity, suspended)) => {
                let recorded = Fetch { steamcmd: Some(identity.clone()), ..fetch };
                if let Err(error) = self.keep(Ledger { fetch: Some(Box::new(recorded)), ..current.clone() }) {
                    let _ = suspended.abandon();
                    let _ = self.keep(current);
                    return Err(error.wire().clone());
                }
                if let Err(error) = suspended.resume() {
                    let _ = self.keep(current);
                    return Err(error.wire().clone());
                }
                self.record("workshop_mod_downloading", json!({"id": id, "title": item.title, "pid": identity.pid}));
                Ok(WorkshopModAdded { id, title: item.title, downloading: true, written: false })
            }
            Err(error) => {
                let _ = self.keep(current);
                Err(error.wire().clone())
            }
        }
    }

    /// At each look: a Workshop download on record, watched to its end, verified by the item's
    /// manifest, and its line written. Works the same for a download an earlier Overwatch began.
    pub(super) fn settle_fetch(&mut self) {
        let Ok(ledger) = ledger_fine(&self.ledger) else { return };
        let ledger = ledger.clone();
        let Some(fetch) = ledger.fetch.as_deref().cloned() else { return };
        if fetch.steamcmd.as_ref().is_some_and(super::refitting::alive) {
            return;
        }
        let installed = crate::papers::workshop(&self.install).ok().and_then(|items| items.into_iter().find(|item| item.id == fetch.id));
        let pak = crate::papers::content_pak(&self.install, &fetch.id);
        // The download is over either way: its record goes first, so the line's write is a
        // plain edit of a stopped install's list.
        if let Err(error) = self.keep(Ledger { fetch: None, ..ledger }) {
            self.memoir.note(format!("watchkeeper: a Workshop download's end couldn't be recorded: {error}"));
            self.ledger_failure = Some(error.to_string());
            return;
        }
        let outcome = match (installed, pak) {
            (Some(item), Ok(Some(pak))) if item.manifest == fetch.content => self.append_mod_line(&pak).map(|_| pak),
            (_, Err(error)) => Err(error.wire().clone()),
            _ => Err(WireError::new(code::UPDATE_FAILED, format!("Workshop item {} didn't download as Steam named it", fetch.id))),
        };
        match outcome {
            Ok(pak) => self.record("workshop_mod_added", json!({"id": fetch.id, "title": fetch.title, "path": pak.display().to_string()})),
            Err(error) => {
                self.fetch_problem = Some(format!("{}: {}", fetch.title.as_deref().unwrap_or(&fetch.id), error.message));
                self.record("workshop_mod_failed", json!({"id": fetch.id, "code": error.code, "message": error.message}));
            }
        }
    }
}

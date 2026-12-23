//! Outfitting: the mod list as the window edits it (`conan-mods.md`, A4.1's contract). An edit
//! is the whole list, made from a base. It's written while nothing runs from the install, and
//! otherwise kept in the docket until the next stop, then written if the file still holds its
//! base, dropped if the file already holds it, or put to the user as a conflict. The server
//! reads `modlist.txt` only at boot, and owns it while it runs (`CLAUDE.md` §4).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::{Watchkeeper, ledger_fine};
use crate::calendar::Ticks;
use crate::docket::{self, Docket};
use crate::ledger::RestartStage;
use crate::modlist::{self, Kind, Listing, Refusal, Settling};
use crate::os::file;
use crate::protocol::{
    EditApplies, ModLineFacts, ModLineList, ModLinesPage, ModLinesParams, ModListEditDiscarded, ModListFacts, ModListKeep, ModListResolved,
    ModListSet, PendingModList, ResolveModListParams, SetModListParams, code,
};
use crate::reckoning::Verdict;

type Answer<T> = std::result::Result<T, WireError>;

/// What each Local line's pak says it carries, kept against the file's size and last-written time
/// so a new cook is read again and a look that changes nothing reads nothing (`conan-mods.md`,
/// step A4.4 opening, item 5). Only the lines on the list or queued are kept.
#[derive(Default)]
pub(super) struct Ladings(HashMap<PathBuf, Laded>);

struct Laded {
    size: u64,
    written: Option<SystemTime>,
    read: Result<crate::lading::Lading, String>,
}

impl Watchkeeper {
    /// Whether the server's own files may be written now: exactly when the world may be touched,
    /// and also between a restart's verified stop and its start, which is when a queued edit
    /// meant for "the next stop" belongs (`conan-mods.md`, amendment of 2026-11-18, item 2).
    pub(super) fn may_write_server_files(&self) -> std::result::Result<(), &'static str> {
        match self.may_touch_world(None) {
            Err(code::RESTARTING) if self.between_restart() => Ok(()),
            other => other,
        }
    }

    /// A restart whose stop is verified and whose start hasn't begun, with nothing else on
    /// record and no server running.
    fn between_restart(&self) -> bool {
        let Ok(ledger) = ledger_fine(&self.ledger) else { return false };
        let stopped = ledger.restart.as_ref().is_some_and(|restart| restart.stage == RestartStage::Stopped);
        stopped && ledger.run.is_none() && ledger.operation.is_none() && ledger.stop.is_none() && ledger.stowage.is_none() && self.verdict.beneath() == &Verdict::Stopped
    }

    pub(super) fn set_mod_list(&mut self, params: SetModListParams) -> Answer<ModListSet> {
        ledger_fine(&self.ledger).map_err(super::refusal)?;
        let listing = modlist::listing(&self.install).map_err(|error| error.wire().clone())?;
        if params.base != listing.base {
            return Err(WireError::new(code::MODLIST_CHANGED, "modlist.txt changed since this list was shown; the window shows it as it is now"));
        }
        let queued = docket::read(&self.quarters).map_err(|error| error.wire().clone())?;
        // Lines already listed, in the file or in the queued edit, are kept even when missing.
        let mut known = listing.entries.clone();
        if let Some(queued) = &queued {
            known.extend(queued.paths.iter().map(|path| modlist::Entry { line: 0, path: path.clone() }));
        }
        let paths = modlist::check(&known, &params.paths).map_err(refused_line)?;
        if self.may_write_server_files().is_ok() {
            let kept = self.write_mod_list(&listing, &paths, "the window")?;
            docket::clear(&self.quarters).map_err(|error| error.wire().clone())?;
            return Ok(ModListSet { written: true, kept });
        }
        let docket = Docket { base: listing.base, paths, queued_at: Ticks::now().to_string(), conflict: None };
        docket::write(&self.quarters, &docket).map_err(|error| error.wire().clone())?;
        self.record("mod_list_queued", json!({"lines": docket.paths.len()}));
        Ok(ModListSet { written: false, kept: None })
    }

    pub(super) fn discard_mod_list_edit(&mut self) -> Answer<ModListEditDiscarded> {
        let Some(queued) = docket::read(&self.quarters).map_err(|error| error.wire().clone())? else {
            return Err(WireError::new(code::NO_MODLIST_EDIT, "No mod-list edit is queued"));
        };
        docket::clear(&self.quarters).map_err(|error| error.wire().clone())?;
        self.record("mod_list_edit_discarded", json!({"lines": queued.paths.len()}));
        Ok(ModListEditDiscarded { paths: shown(&queued.paths) })
    }

    pub(super) fn resolve_mod_list(&mut self, params: ResolveModListParams) -> Answer<ModListResolved> {
        let queued = docket::read(&self.quarters).map_err(|error| error.wire().clone())?;
        let Some(queued) = queued.filter(|queued| queued.conflict.is_some()) else {
            return Err(WireError::new(code::NO_MODLIST_EDIT, "No mod-list conflict is waiting"));
        };
        match params.keep {
            ModListKeep::File => {
                docket::clear(&self.quarters).map_err(|error| error.wire().clone())?;
                self.record("mod_list_conflict_resolved", json!({"kept": "file"}));
                Ok(ModListResolved { written: false })
            }
            ModListKeep::Yours => {
                // Yours, made again from the file as it is now.
                let listing = modlist::listing(&self.install).map_err(|error| error.wire().clone())?;
                self.record("mod_list_conflict_resolved", json!({"kept": "yours"}));
                if self.may_write_server_files().is_ok() {
                    self.write_mod_list(&listing, &queued.paths, "a conflict, kept as yours")?;
                    docket::clear(&self.quarters).map_err(|error| error.wire().clone())?;
                    return Ok(ModListResolved { written: true });
                }
                let again = Docket { base: listing.base, conflict: None, ..queued };
                docket::write(&self.quarters, &again).map_err(|error| error.wire().clone())?;
                Ok(ModListResolved { written: false })
            }
        }
    }

    /// At each look, and before every start: a queued edit is settled once the server's files may
    /// be written. A problem is noted once, kept for the snapshot, and the edit stays queued.
    pub(super) fn settle_docket(&mut self) {
        if self.may_write_server_files().is_err() {
            return;
        }
        let outcome = self.try_settle_docket();
        if let Err(error) = &outcome
            && self.docket_problem.as_deref() != Some(error.message.as_str())
        {
            self.memoir.note(format!("watchkeeper: the queued mod list couldn't be settled: {}", error.message));
        }
        self.docket_problem = outcome.err().map(|error| error.message);
    }

    fn try_settle_docket(&mut self) -> Answer<()> {
        let Some(queued) = docket::read(&self.quarters).map_err(|error| error.wire().clone())? else { return Ok(()) };
        if queued.conflict.is_some() {
            return Ok(());
        }
        let listing = modlist::listing(&self.install).map_err(|error| error.wire().clone())?;
        match modlist::settling(&queued.base, &queued.paths, &listing) {
            Settling::Write => {
                self.write_mod_list(&listing, &queued.paths, "the queued edit, at the stop")?;
                docket::clear(&self.quarters).map_err(|error| error.wire().clone())?;
            }
            Settling::Already => {
                docket::clear(&self.quarters).map_err(|error| error.wire().clone())?;
                self.record("mod_list_edit_already_there", json!({"lines": queued.paths.len()}));
            }
            Settling::Conflict => {
                let file: Vec<PathBuf> = listing.entries.iter().map(|entry| entry.path.clone()).collect();
                let conflict = Docket { conflict: Some(file), ..queued };
                docket::write(&self.quarters, &conflict).map_err(|error| error.wire().clone())?;
                self.record("mod_list_conflict", json!({"queued": conflict.paths.len(), "file": listing.entries.len()}));
            }
        }
        Ok(())
    }

    /// Appends one line to the list as the file holds it now, unless it's there already: a
    /// Workshop mod just downloaded (`provisioning`, `refitting`). Only while no server runs from
    /// the install: the server reads the list at boot and owns it while it runs (`CLAUDE.md` §4).
    /// A queued edit isn't touched; it settles against the file as it then is.
    pub(super) fn append_mod_line(&mut self, pak: &std::path::Path) -> Answer<()> {
        let running = matches!(&self.ledger, crate::ledger::Read::Fine(ledger) if ledger.run.is_some()) || self.watched.is_some();
        if running {
            return Err(WireError::new(code::ALREADY_RUNNING, "A server runs from the install; its mod list isn't written while it does"));
        }
        let listing = modlist::listing(&self.install).map_err(|error| error.wire().clone())?;
        if listing.entries.iter().any(|entry| entry.path.as_os_str().eq_ignore_ascii_case(pak.as_os_str())) {
            return Ok(());
        }
        let mut paths: Vec<PathBuf> = listing.entries.iter().map(|entry| entry.path.clone()).collect();
        paths.push(pak.to_path_buf());
        self.write_mod_list(&listing, &paths, "a Workshop mod, once downloaded").map(|_| ())
    }

    /// Writes the list, after keeping the file it replaces. Only ever called once
    /// `may_write_server_files` has answered.
    fn write_mod_list(&mut self, listing: &Listing, paths: &[PathBuf], why: &str) -> Answer<Option<String>> {
        let target = self.install.modlist();
        let kept = if listing.base == modlist::ABSENT {
            // The server's own `Mods` folder, made if an install has none yet.
            if let Some(folder) = target.parent() {
                std::fs::create_dir_all(folder).map_err(|error| crate::error::Error::file(crate::error::Code::ModlistUnreadable, "create", folder, &error).wire().clone())?;
            }
            None
        } else {
            let old = std::fs::read(&target).map_err(|error| crate::error::Error::file(crate::error::Code::ModlistUnreadable, "read", &target, &error).wire().clone())?;
            // The file changed between the listing and now: never write over what wasn't checked.
            if modlist::base_of(&old) != listing.base {
                return Err(WireError::new(code::MODLIST_CHANGED, "modlist.txt changed while it was being written; nothing was written"));
            }
            Some(docket::keep_replaced(&self.quarters, &old, Ticks::now()).map_err(|error| error.wire().clone())?)
        };
        file::replace(&target, &modlist::render(paths)).map_err(|error| error.wire().clone())?;
        let kept = kept.map(|path| path.display().to_string());
        self.record("mod_list_written", json!({"lines": paths.len(), "why": why, "kept": kept}));
        Ok(kept)
    }

    /// Reads again the pak of each Local line on the list or queued whose file changed, and
    /// forgets the rest. A line whose file can't be read is left out: its problem is the line's.
    pub(super) fn refresh_ladings(&mut self) {
        let listed = modlist::listing(&self.install).map(|listing| listing.entries.into_iter().map(|entry| entry.path).collect::<Vec<_>>()).unwrap_or_default();
        let queued = docket::read(&self.quarters).ok().flatten().map(|queued| [queued.paths, queued.conflict.unwrap_or_default()].concat()).unwrap_or_default();
        let mut kept = HashMap::new();
        for path in listed.into_iter().chain(queued) {
            if kept.contains_key(&path) || modlist::kind(&path) != Kind::Local || modlist::resolve(&path).is_err() {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&path) else { continue };
            let (size, written) = (meta.len(), meta.modified().ok());
            let laded = match self.ladings.0.remove(&path) {
                Some(laded) if laded.size == size && laded.written == written => laded,
                _ => Laded { size, written, read: crate::lading::read(&path).map_err(|why| why.0) },
            };
            kept.insert(path, laded);
        }
        self.ladings.0 = kept;
    }

    /// The Workshop items the Local lines' paks name, for the update check to ask Steam about:
    /// their pictures, never their downloads (step A4.4 opening, items 3 and 4).
    pub(super) fn packed_workshop_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.ladings.0.values().filter_map(|laded| laded.read.as_ref().ok()?.workshop_id.clone()).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// The mod list for the snapshot: the file's lines, whether each resolves and, for a run
    /// that's Running, whether it mounted; the queued edit; what an edit now would do.
    /// Every line `mod_lines` can answer, described once: the file's, the queued edit's and a
    /// conflict's. The snapshot sums it up; `mod_lines` pages through it.
    pub(super) fn mod_lines_read(&self) -> ModLines {
        let mounted: Option<Vec<String>> = self
            .tail
            .as_ref()
            .filter(|_| self.watched.is_some() && matches!(self.verdict.beneath(), Verdict::Running))
            .map(|tail| tail.mounted().iter().map(|path| path.to_lowercase()).collect())
            .filter(|mounted: &Vec<String>| !mounted.is_empty());
        // Names and pictures from the last check's Workshop answer (A4.3 opening, item 3).
        let published: Vec<crate::workshop::Published> = self.last_check().and_then(|checked| checked.survey.workshop.as_ref().ok().cloned()).unwrap_or_default();
        let described = |paths: &[PathBuf]| {
            let on_list: Vec<String> = paths.iter().filter_map(|path| match modlist::kind(path) {
                Kind::Workshop(id) => Some(id),
                Kind::Local => None,
            }).collect();
            let seen = Seen { mounted: mounted.as_deref(), published: &published, ladings: &self.ladings, workshop_lines: &on_list };
            paths.iter().map(|path| line_facts(path, &seen)).collect::<Vec<_>>()
        };
        let (queued, queued_problem) = match docket::read(&self.quarters) {
            Ok(queued) => (
                queued.map(|queued| Queued { at: queued.queued_at, lines: described(&queued.paths), conflict: queued.conflict.as_deref().map(described) }),
                self.docket_problem.clone(),
            ),
            Err(error) => (None, Some(error.to_string())),
        };
        let file = modlist::listing(&self.install).map(|listing| {
            let paths: Vec<PathBuf> = listing.entries.iter().map(|entry| entry.path.clone()).collect();
            (listing.base, described(&paths))
        }).map_err(|error| error.wire().clone());
        // Every fact a page carries goes into the revision, so a window never keeps lines the
        // Overwatch would now describe differently.
        let revision = modlist::base_of(format!("{file:?}{queued:?}").as_bytes());
        ModLines { file, queued, queued_problem, revision }
    }

    /// The snapshot's summary of the mod list: counts, never the lines (amendment of 2026-12-23).
    pub(super) fn mod_list_facts(&self, read: &ModLines) -> ModListFacts {
        let applies = if self.may_write_server_files().is_ok() { EditApplies::Now } else { EditApplies::AtNextStop };
        let downloading = match &self.ledger {
            crate::ledger::Read::Fine(ledger) => ledger.fetch.as_ref().map(|fetch| fetch.id.clone()),
            _ => None,
        };
        let (waiting, waiting_problem) = match docket::workshop_adds(&self.quarters) {
            Ok(ids) => (count(ids.len()), None),
            Err(error) => (0, Some(error.to_string())),
        };
        let (lines, base, problem) = match &read.file {
            Ok((base, lines)) => (count(lines.len()), Some(base.clone()), None),
            Err(error) => (0, None, Some(error.message.clone())),
        };
        ModListFacts {
            lines,
            revision: read.revision.clone(),
            base,
            problem,
            applies,
            pending: read.queued.as_ref().map(|queued| PendingModList {
                lines: count(queued.lines.len()),
                queued_at: queued.at.clone(),
                conflict: queued.conflict.as_ref().map(|conflict| count(conflict.len())),
            }),
            pending_problem: read.queued_problem.clone(),
            downloading,
            waiting,
            download_problem: self.fetch_problem.clone().or(waiting_problem),
            steam_key: matches!(crate::steam_key::read(&self.quarters), Ok(Some(_))),
        }
    }

    /// One page of a list's lines, read as the snapshot was.
    pub(super) fn mod_lines(&self, params: &ModLinesParams) -> Answer<ModLinesPage> {
        let read = self.mod_lines_read();
        let lines = match (params.list, &read.file, &read.queued) {
            (ModLineList::File, Ok((_, lines)), _) => lines,
            (ModLineList::File, Err(error), _) => return Err(error.clone()),
            (ModLineList::Queued, _, Some(queued)) => &queued.lines,
            (ModLineList::Conflict, _, Some(Queued { conflict: Some(conflict), .. })) => conflict,
            (ModLineList::Queued | ModLineList::Conflict, _, _) => {
                return Err(WireError::new(code::NO_MODLIST_EDIT, "No queued mod-list edit, or no conflict, to read"));
            }
        };
        Ok(page(lines, params.from, &read.revision))
    }
}

/// What `mod_lines_read` found.
pub(super) struct ModLines {
    /// The file's base and lines, or why it can't be read (never read as empty).
    pub(super) file: std::result::Result<(String, Vec<ModLineFacts>), WireError>,
    pub(super) queued: Option<Queued>,
    /// Why the docket can't be read, when it can't.
    pub(super) queued_problem: Option<String>,
    pub(super) revision: String,
}

#[derive(Debug)]
pub(super) struct Queued {
    at: String,
    lines: Vec<ModLineFacts>,
    conflict: Option<Vec<ModLineFacts>>,
}

/// A page's budget: well inside the conduit's 64 KiB (`mosaic_core::conduit::MAX_MESSAGE_BYTES`),
/// with room for the reply's envelope.
const PAGE_BYTES: usize = 40 * 1024;

/// The lines from `from` that fit `PAGE_BYTES`, at least one, so every page moves on.
fn page(lines: &[ModLineFacts], from: u32, revision: &str) -> ModLinesPage {
    let start = (from as usize).min(lines.len());
    let mut taken = Vec::new();
    let mut bytes = 0;
    for line in &lines[start..] {
        // invariant: a line is strings, bools and options of them, which always encode; were one
        // ever refused, its Debug text stands in for its size, never zero.
        let size = serde_json::to_vec(line).map_or_else(|_| format!("{line:?}").len(), |encoded| encoded.len()) + 1;
        if !taken.is_empty() && bytes + size > PAGE_BYTES {
            break;
        }
        bytes += size;
        taken.push(line.clone());
    }
    let end = start + taken.len();
    ModLinesPage { revision: revision.to_string(), total: count(lines.len()), next: (end < lines.len()).then(|| count(end)), lines: taken }
}

/// A list's length as the protocol counts it.
fn count(length: usize) -> u32 {
    // invariant: a mod list is lines of a text file the server reads; it never nears four billion.
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// What a line is described against.
struct Seen<'a> {
    mounted: Option<&'a [String]>,
    published: &'a [crate::workshop::Published],
    ladings: &'a Ladings,
    /// The Workshop ids of the list the line is on.
    workshop_lines: &'a [String],
}

/// One line as the snapshot describes it: its name, its Workshop item, whether its file can be
/// read and, for a run that's Running, whether it mounted. A Local line's name and the item it
/// names come from its pak (step A4.4 opening, items 2 to 4).
fn line_facts(path: &Path, seen: &Seen) -> ModLineFacts {
    let shown = path.display().to_string();
    let workshop_id = match modlist::kind(path) {
        Kind::Workshop(id) => Some(id),
        Kind::Local => None,
    };
    let laded = seen.ladings.0.get(path).map(|laded| &laded.read);
    let lading = laded.and_then(|read| read.as_ref().ok());
    let packed_workshop_id = lading.and_then(|lading| lading.workshop_id.clone());
    let local_picture = modlist::dev_kit_preview(path).and_then(|preview| std::fs::metadata(preview).ok()).is_some_and(|meta| meta.is_file() && meta.len() <= MOST_SOURCE);
    let item = workshop_id.as_ref().or(packed_workshop_id.as_ref()).and_then(|id| seen.published.iter().find(|item| &item.id == id));
    let name = match (&workshop_id, lading) {
        (Some(_), _) => item.and_then(|item| item.title.clone()),
        (None, Some(lading)) => Some(lading.name.clone()),
        (None, None) => None,
    };
    ModLineFacts {
        name: name.unwrap_or_else(|| modlist::shown_name(path)),
        // A Dev Kit cook's own preview comes first: it's the one to be uploaded (item 3).
        picture: if workshop_id.is_none() && local_picture { None } else { item.and_then(|item| item.picture.clone()) },
        gone_from_workshop: workshop_id.is_some() && item.is_some_and(|item| item.content.is_none()),
        local_picture,
        twin: packed_workshop_id.as_ref().is_some_and(|id| seen.workshop_lines.contains(id)),
        packed_problem: laded.and_then(|read| read.as_ref().err().cloned()),
        packed_workshop_id,
        workshop_id,
        problem: modlist::resolve(path).err().map(|why| why.code().to_string()),
        mounted: seen.mounted.map(|mounted| mounted.contains(&shown.to_lowercase())),
        path: shown,
    }
}

/// The largest `preview.png` read. What's sent is its miniature, at most `miniature::MOST`, so its
/// data URL fits one conduit message (64 KiB, `mosaic_core::conduit::MAX_MESSAGE_BYTES`); a reply
/// over it would drop the window's connection (seen 2026-11-21 with an 845 KB preview sent whole).
const MOST_SOURCE: u64 = 16 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

impl Watchkeeper {
    /// A Local line's picture, read only for a line on the list or queued, and only its mod's
    /// `preview.png`: never a path the window names.
    pub(super) fn mod_picture(&self, params: crate::protocol::ModPictureParams) -> Answer<crate::protocol::ModPicture> {
        let none = |why: &str| WireError::new(code::NO_PICTURE, format!("No picture for {}: {why}", params.line)).with("line", &params.line);
        let listing = modlist::listing(&self.install).map_err(|error| error.wire().clone())?;
        let queued = docket::read(&self.quarters).ok().flatten().map(|queued| queued.paths).unwrap_or_default();
        let known = listing.entries.iter().map(|entry| &entry.path).chain(queued.iter()).any(|path| path.as_os_str().eq_ignore_ascii_case(params.line.as_str()));
        if !known {
            return Err(none("it isn't on the mod list"));
        }
        let preview = modlist::dev_kit_preview(std::path::Path::new(&params.line)).ok_or_else(|| none("it isn't a Dev Kit cook"))?;
        let mut bytes = Vec::new();
        std::fs::File::open(&preview)
            .and_then(|file| std::io::Read::read_to_end(&mut std::io::Read::take(file, MOST_SOURCE + 1), &mut bytes))
            .map_err(|error| none(&format!("{} can't be read: {error}", preview.display())))?;
        if !bytes.starts_with(PNG_SIGNATURE) {
            return Err(none(&format!("{} isn't a PNG", preview.display())));
        }
        if bytes.len() as u64 > MOST_SOURCE {
            return Err(none(&format!("{} is larger than the 16 MiB a picture may be read from", preview.display())).with("too_large", true));
        }
        let small = crate::miniature::miniature(&bytes).map_err(|why| none(&format!("{}: {}", preview.display(), why.0)))?;
        Ok(crate::protocol::ModPicture { data_url: format!("data:image/png;base64,{}", base64(&small)) })
    }
}

/// Standard Base64 with padding, for a data URL.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(ALPHABET[((triple >> (18 - 6 * index)) & 0x3f) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn shown(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|path| path.display().to_string()).collect()
}

fn refused_line(refusal: Refusal) -> WireError {
    let (why, line, message) = match refusal {
        Refusal::NotAbsolute(line) => ("not_absolute", line, "isn't a full path"),
        Refusal::NotAPak(line) => ("not_a_pak", line, "isn't a .pak file"),
        Refusal::Twice(line) => ("twice", line, "is listed twice"),
        Refusal::Unresolved("missing", line) => ("missing", line, "doesn't exist"),
        Refusal::Unresolved(why, line) => (why, line, "can't be read"),
    };
    WireError::new(code::MODLIST_LINE_REFUSED, format!("{line} {message}")).with("line", &line).with("why", why)
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_is_the_standard_alphabet_with_padding() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(super::base64(&[0xff, 0xfe, 0xfd]), "//79");
    }
}

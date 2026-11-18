//! The roster: the installs this window knows, which are the installs some Overwatch has kept
//! records for (`gui-plumbing.md`, amendment of 2026-11-17, item 1). The window keeps no list of
//! its own: it reads the Overwatches' data folders through the Overwatch crate, and an install is
//! added by starting its Overwatch, which validates the folder itself.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use conan_dlo::install::Install;
use conan_dlo::quarters;
use mosaic_core::conduit::Error as WireError;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

use crate::summons;

/// The code a roster lookup fails with when the window names an install the records don't.
pub const UNKNOWN_INSTALL: &str = "unknown_install";

/// Whether an install's folder is where its records say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Presence {
    Present,
    /// Gone, perhaps moved: its Overwatch would find its records orphaned (D1).
    Missing,
    /// It couldn't be checked; the reason is among the roster's problems.
    Unknown,
}

/// An install the window knows.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Known {
    pub id: String,
    /// The install's final path, as its records name it.
    pub install: String,
    /// Its folder's name, for a picker.
    pub name: String,
    pub presence: Presence,
}

/// The installs the Overwatches' records name, as the window's picker lists them.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Roster {
    pub installs: Vec<Known>,
    /// What couldn't be read; while any, the list may be short.
    pub problems: Vec<String>,
}

/// The installs the Overwatches' records name.
pub fn read() -> Result<Roster, WireError> {
    let root = quarters::root().map_err(|error| error.wire().clone())?;
    let (kept, mut problems) = quarters::kept(&root);
    let installs = kept
        .into_iter()
        .map(|kept| {
            let path = Path::new(&kept.install);
            let presence = match fs::metadata(path) {
                Ok(meta) if meta.is_dir() => Presence::Present,
                Ok(_) => Presence::Missing,
                Err(error) if error.kind() == ErrorKind::NotFound => Presence::Missing,
                Err(error) => {
                    problems.push(format!("can't check {}: {error}", kept.install));
                    Presence::Unknown
                }
            };
            let name = path.file_name().map_or_else(|| kept.install.clone(), |name| name.to_string_lossy().into_owned());
            Known { id: kept.id, install: kept.install, name, presence }
        })
        .collect();
    Ok(Roster { installs, problems })
}

/// The install the roster knows by `id`, opened: the folder must still be a Conan install.
pub fn find(id: &str) -> Result<Install, WireError> {
    let roster = read()?;
    let known = roster.installs.iter().find(|known| known.id == id).ok_or_else(|| {
        WireError::new(UNKNOWN_INSTALL, "No Overwatch's records name that install").with("id", id)
    })?;
    Install::open(Path::new(&known.install)).map_err(|error| error.wire().clone())
}

#[tauri::command]
pub fn installs() -> Result<Roster, WireError> {
    read()
}

/// Asks for a folder, then starts its Overwatch, which validates it and keeps records for it from
/// then on. Returns the new install's id, or nothing when the picker was closed.
#[tauri::command]
pub async fn add_install(app: AppHandle) -> Result<Option<String>, WireError> {
    let (picked, chosen) = oneshot::channel();
    app.dialog().file().set_title("Choose a Conan Exiles dedicated server folder").pick_folder(move |folder| {
        let _ = picked.send(folder);
    });
    let Some(folder) = chosen.await.map_err(|_| WireError::new(code::PICKER_CLOSED, "The folder picker closed without answering"))? else {
        return Ok(None);
    };
    let path: PathBuf = folder.into_path().map_err(|error| WireError::new(code::PICKER_CLOSED, format!("The folder picker's answer isn't a path: {error}")))?;
    let install = Install::open(&path).map_err(|error| error.wire().clone())?;
    summons::summon(&install).await?;
    Ok(Some(install.id()))
}

mod code {
    /// The folder picker ended without an answer the window can use.
    pub const PICKER_CLOSED: &str = "picker_closed";
}

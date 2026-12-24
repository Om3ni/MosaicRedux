//! The picker: the shell's one way to ask the person for a folder or a file, through Windows'
//! own dialog. The webview gets no filesystem (`CLAUDE.md` §8): it receives only the path the
//! person chose, and whatever it does with that path the Overwatch validates.

use std::path::PathBuf;

use mosaic_core::conduit::Error as WireError;
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::oneshot;

/// Asks for a folder. Nothing when the dialog was closed.
pub async fn folder(app: &AppHandle, title: &str) -> Result<Option<PathBuf>, WireError> {
    let (picked, chosen) = oneshot::channel();
    app.dialog().file().set_title(title).pick_folder(move |folder| {
        let _ = picked.send(folder);
    });
    answer(chosen.await)
}

/// Asks for one file of the kind named. Nothing when the dialog was closed.
pub async fn file(app: &AppHandle, title: &str, kind: &str, extensions: &[&str]) -> Result<Option<PathBuf>, WireError> {
    let (picked, chosen) = oneshot::channel();
    app.dialog().file().set_title(title).add_filter(kind, extensions).pick_file(move |file| {
        let _ = picked.send(file);
    });
    answer(chosen.await)
}

fn answer(chosen: Result<Option<FilePath>, oneshot::error::RecvError>) -> Result<Option<PathBuf>, WireError> {
    let Some(path) = chosen.map_err(|_| WireError::new(code::PICKER_CLOSED, "The picker closed without answering"))? else {
        return Ok(None);
    };
    path.into_path().map(Some).map_err(|error| WireError::new(code::PICKER_CLOSED, format!("The picker's answer isn't a path: {error}")))
}

/// The files the window may ask for, each with its own dialog: a mod's `.pak`, for the mod list
/// (`conan-mods.md`, A4.1's contract), or a world to mount (`build-plan.md`, amendment of
/// 2026-12-24, item 5). The path goes back to the window as chosen; the Overwatch checks it when
/// it's used.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wanted {
    Pak,
    World,
}

#[tauri::command]
pub async fn pick_file(app: AppHandle, wanted: Wanted) -> Result<Option<String>, WireError> {
    let (title, kind, extension) = match wanted {
        Wanted::Pak => ("Choose a mod's .pak", "Mod (.pak)", "pak"),
        Wanted::World => ("Choose a world to mount", "Conan world (.db)", "db"),
    };
    Ok(file(&app, title, kind, &[extension]).await?.map(|path| path.display().to_string()))
}

pub mod code {
    /// The picker ended without an answer the window can use.
    pub const PICKER_CLOSED: &str = "picker_closed";
}

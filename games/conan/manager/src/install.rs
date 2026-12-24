//! A Conan install: its root folder, resolved to a final path, and where the server's
//! programs live in it (`docs/evidence/conan-process-layout.md` §1–2).

use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::error::{Code, Error, Result};
use crate::os::path::final_path;

/// The stub, which the launcher starts and which starts the server.
pub const STUB: &str = "ConanSandboxServer.exe";
/// The server itself.
pub const SERVER: &str = "ConanSandboxServer-Win64-Shipping.exe";
const SERVER_FOLDER: [&str; 3] = ["ConanSandbox", "Binaries", "Win64"];
/// What the server writes as it runs, under the install.
const SAVED_FOLDER: [&str; 2] = ["ConanSandbox", "Saved"];
/// Where each run writes its `ConanSandbox*.log` (`docs/evidence/conan-run-identity.md`).
const LOGS: &str = "Logs";
/// The mod list the server reads at boot (`docs/evidence/conan-mods.md` finding 1).
const MODLIST: [&str; 3] = ["ConanSandbox", "Mods", "modlist.txt"];
/// The world a dedicated server always opens (`docs/evidence/conan-saves.md` §1).
const WORLD: &str = "game_0.db";
/// Where Steam records the installed server build (app 443030), under the install root.
const SERVER_MANIFEST: [&str; 2] = ["steamapps", "appmanifest_443030.acf"];
/// Where Steam records the Workshop items (app 440900) downloaded into the install.
const WORKSHOP_MANIFEST: [&str; 3] = ["steamapps", "workshop", "appworkshop_440900.acf"];
/// The window the server owns and the vendor closes to stop it
/// (`docs/evidence/conan-official-launcher-shutdown.md`, "Target window").
pub const CONTROL_WINDOW_CLASS: &str = "Conan Exiles Control Window";
/// A mutex name is limited to MAX_PATH characters; a whole pipe name to 256.
const MUTEX_NAME_LIMIT: usize = 260;
const PIPE_NAME_LIMIT: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    root: PathBuf,
}

impl Install {
    /// Opens the install at `path`: it must be a readable folder holding the stub.
    pub fn open(path: &Path) -> Result<Install> {
        let unreadable = || format!("Can't read the install folder {}", path.display());
        let root = final_path(path).map_err(|error| error.recode(Code::InstallUnreadable, unreadable()))?;
        let metadata = std::fs::metadata(&root).map_err(|error| {
            Error::new(Code::InstallUnreadable, unreadable()).with("path", path.display()).with("io_error", error)
        })?;
        if !metadata.is_dir() {
            return Err(Error::new(Code::NotAConanInstall, format!("{} is a file, not an install folder", path.display()))
                .with("path", path.display()));
        }
        let install = Install { root };
        match std::fs::metadata(install.stub()) {
            Ok(stub) if stub.is_file() => Ok(install),
            Ok(_) => Err(not_an_install(path, &install)),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(not_an_install(path, &install)),
            Err(error) => Err(Error::new(Code::InstallUnreadable, format!("Can't read {}", install.stub().display()))
                .with("path", install.stub().display())
                .with("io_error", error)),
        }
    }

    /// A folder that will be an install once the server is downloaded into it: a readable folder,
    /// with or without the stub. Only `slipway` calls this; everything else opens with `open`.
    pub(crate) fn unbuilt(path: &Path) -> Result<Install> {
        let unreadable = || format!("Can't read the folder {}", path.display());
        let root = final_path(path).map_err(|error| error.recode(Code::InstallUnreadable, unreadable()))?;
        let metadata = std::fs::metadata(&root).map_err(|error| {
            Error::new(Code::InstallUnreadable, unreadable()).with("path", path.display()).with("io_error", error)
        })?;
        if !metadata.is_dir() {
            return Err(Error::new(Code::NotAConanInstall, format!("{} is a file, not a folder", path.display())).with("path", path.display()));
        }
        Ok(Install { root })
    }

    /// An install whose root the caller has already resolved to a final path.
    #[cfg(test)]
    pub(crate) fn at_final_path(root: PathBuf) -> Install {
        Install { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn stub(&self) -> PathBuf {
        self.root.join(STUB)
    }

    pub fn server(&self) -> PathBuf {
        SERVER_FOLDER.iter().fold(self.root.clone(), |path, part| path.join(part)).join(SERVER)
    }

    /// Whether a final path lies inside this install.
    pub fn contains(&self, final_image: &Path) -> bool {
        final_image.starts_with(&self.root)
    }

    /// `ConanSandbox\Saved\Logs`.
    pub fn logs(&self) -> PathBuf {
        self.saved().join(LOGS)
    }

    /// `ConanSandbox\Saved\game_0.db`.
    pub fn world(&self) -> PathBuf {
        self.saved().join(WORLD)
    }

    /// `ConanSandbox\Mods\modlist.txt`.
    pub fn modlist(&self) -> PathBuf {
        MODLIST.iter().fold(self.root.clone(), |path, part| path.join(part))
    }

    /// `steamapps\appmanifest_443030.acf`: Steam's record of the installed server build.
    pub fn server_manifest(&self) -> PathBuf {
        SERVER_MANIFEST.iter().fold(self.root.clone(), |path, part| path.join(part))
    }

    /// `steamapps\workshopppworkshop_440900.acf`: Steam's record of the Workshop items here.
    pub fn workshop_manifest(&self) -> PathBuf {
        WORKSHOP_MANIFEST.iter().fold(self.root.clone(), |path, part| path.join(part))
    }

    /// `ConanSandbox\Saved`: the world, Conan's own backups of it, and its logs.
    pub fn saved(&self) -> PathBuf {
        SAVED_FOLDER.iter().fold(self.root.clone(), |path, part| path.join(part))
    }

    /// The install's identity among the Overwatch's data folders: the SHA-1 of its final path
    /// in UTF-16LE, as lowercase hex (`conan-recovery.md` D1). The same final path keys the
    /// mutex and the pipe, so one path always means one Overwatch and one data folder.
    pub fn id(&self) -> String {
        let bytes: Vec<u8> = self.root.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
        sha1_smol::Sha1::from(bytes).digest().to_string()
    }

    /// The name of the mutex that marks this install's one Overwatch (`CLAUDE.md` §3). It
    /// lives in the `Global\` namespace, so Overwatches in different logon sessions still
    /// collide.
    pub fn overwatch_mutex_name(&self) -> Result<OsString> {
        self.overwatch_name(r"Global\", MUTEX_NAME_LIMIT)
    }

    /// The name of the Overwatch's pipe, which every client derives from the install path
    /// (`docs/design/gui-plumbing.md` §1).
    pub fn overwatch_pipe_name(&self) -> Result<OsString> {
        self.overwatch_name(r"\\.\pipe\", PIPE_NAME_LIMIT)
    }

    /// `<namespace>Mosaic-Conan-Manager-<final path>`. Keyed on the final path, so every
    /// spelling of the folder gives the same name. Backslashes become `/`: neither a mutex
    /// nor a pipe name may contain one after its namespace.
    ///
    /// The prefix is a contract, not a label: it stays `Mosaic-Conan-Manager-` although the
    /// program is now the Overwatch (`conan-lifecycle.md`, amendment of 2026-11-18, the rename).
    /// An older build left on the machine names the same mutex, so it and this one can never
    /// both claim an install (`CLAUDE.md` §3). Changing it needs the user's decision.
    fn overwatch_name(&self, namespace: &str, limit: usize) -> Result<OsString> {
        let mut name: Vec<u16> = format!("{namespace}Mosaic-Conan-Manager-").encode_utf16().collect();
        name.extend(self.root.as_os_str().encode_wide().map(|c| if c == u16::from(b'\\') { u16::from(b'/') } else { c }));
        if name.len() > limit {
            return Err(Error::new(
                Code::InstallPathTooLong,
                format!("The install path is too long to name its Overwatch ({} characters)", self.root.as_os_str().len()),
            )
            .with("path", self.root.display())
            .with("limit", limit));
        }
        Ok(OsString::from_wide(&name))
    }
}

fn not_an_install(path: &Path, install: &Install) -> Error {
    Error::new(Code::NotAConanInstall, format!("{} has no {STUB}, so it isn't a Conan install", path.display()))
        .with("path", path.display())
        .with("expected", install.stub().display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_live_where_the_evidence_says() {
        let install = Install::at_final_path(PathBuf::from(r"C:\Conan"));
        assert_eq!(install.stub(), PathBuf::from(r"C:\Conan\ConanSandboxServer.exe"));
        assert_eq!(
            install.server(),
            PathBuf::from(r"C:\Conan\ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe")
        );
    }

    #[test]
    fn contains_compares_whole_folder_names() {
        let install = Install::at_final_path(PathBuf::from(r"C:\Conan"));
        assert!(install.contains(Path::new(r"C:\Conan\ConanSandboxServer.exe")));
        assert!(!install.contains(Path::new(r"C:\Conan2\ConanSandboxServer.exe")));
    }

    #[test]
    fn the_overwatch_mutex_and_pipe_are_keyed_on_the_path() {
        let install = Install::at_final_path(PathBuf::from(r"C:\Mosaic\Conan"));
        assert_eq!(install.overwatch_mutex_name().expect("name"), OsString::from(r"Global\Mosaic-Conan-Manager-C:/Mosaic/Conan"));
        assert_eq!(install.overwatch_pipe_name().expect("pipe"), OsString::from(r"\\.\pipe\Mosaic-Conan-Manager-C:/Mosaic/Conan"));
        let deep = Install::at_final_path(PathBuf::from(format!(r"C:\{}", "x".repeat(300))));
        assert_eq!(deep.overwatch_mutex_name().expect_err("too long").code(), Code::InstallPathTooLong);
        assert_eq!(deep.overwatch_pipe_name().expect_err("too long").code(), Code::InstallPathTooLong);
    }

    #[test]
    fn the_id_is_the_sha1_of_the_final_path_in_utf16le() {
        // Python: hashlib.sha1(r"C:\Mosaic\Conan".encode("utf-16-le")).hexdigest()
        let install = Install::at_final_path(PathBuf::from(r"C:\Mosaic\Conan"));
        assert_eq!(install.id(), "5412c32367893df9b70d556ca520c59ebe3e0ed4");
        assert_eq!(install.logs(), PathBuf::from(r"C:\Mosaic\Conan\ConanSandbox\Saved\Logs"));
        assert_eq!(install.world(), PathBuf::from(r"C:\Mosaic\Conan\ConanSandbox\Saved\game_0.db"));
        assert_eq!(install.modlist(), PathBuf::from(r"C:\Mosaic\Conan\ConanSandbox\Mods\modlist.txt"));
    }

    #[test]
    fn a_folder_without_the_stub_is_not_an_install() {
        let here = std::env::temp_dir();
        assert_eq!(Install::open(&here).expect_err("temp dir").code(), Code::NotAConanInstall);
        let missing = here.join("mosaic-no-such-install");
        assert_eq!(Install::open(&missing).expect_err("missing").code(), Code::InstallUnreadable);
    }
}

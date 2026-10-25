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
/// The window the server owns and the vendor closes to stop it
/// (`docs/evidence/conan-official-launcher-shutdown.md`, "Target window").
pub const CONTROL_WINDOW_CLASS: &str = "Conan Exiles Control Window";
/// Named-object names are limited to MAX_PATH characters.
const MUTEX_NAME_LIMIT: usize = 260;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    root: PathBuf,
}

impl Install {
    /// Opens the install at `path`: it must be a readable folder holding the stub.
    pub fn open(path: &Path) -> Result<Install> {
        let unreadable = |error: Error| {
            error.recode(Code::InstallUnreadable, format!("Can't read the install folder {}", path.display()))
        };
        let root = final_path(path).map_err(unreadable)?;
        let metadata = std::fs::metadata(&root).map_err(|error| {
            Error::new(Code::InstallUnreadable, format!("Can't read the install folder {}", path.display()))
                .with("path", path.display())
                .with("io_error", error)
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

    /// The name of the mutex that marks this install's one manager (`CLAUDE.md` §3). It's
    /// keyed on the final path, so every spelling of the folder names the same mutex, and
    /// it lives in the `Global\` namespace, so managers in different logon sessions still
    /// collide. Backslashes become `/`: a mutex name can't contain one.
    pub fn manager_mutex_name(&self) -> Result<OsString> {
        let mut name: Vec<u16> = r"Global\Mosaic-Conan-Manager-".encode_utf16().collect();
        name.extend(self.root.as_os_str().encode_wide().map(|c| if c == u16::from(b'\\') { u16::from(b'/') } else { c }));
        if name.len() > MUTEX_NAME_LIMIT {
            return Err(Error::new(
                Code::InstallPathTooLong,
                format!("The install path is too long to name its manager ({} characters)", self.root.as_os_str().len()),
            )
            .with("path", self.root.display())
            .with("limit", MUTEX_NAME_LIMIT));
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
    fn the_manager_mutex_is_global_and_keyed_on_the_path() {
        let install = Install::at_final_path(PathBuf::from(r"C:\Mosaic\Conan"));
        assert_eq!(install.manager_mutex_name().expect("name"), OsString::from(r"Global\Mosaic-Conan-Manager-C:/Mosaic/Conan"));
        let deep = Install::at_final_path(PathBuf::from(format!(r"C:\{}", "x".repeat(300))));
        assert_eq!(deep.manager_mutex_name().expect_err("too long").code(), Code::InstallPathTooLong);
    }

    #[test]
    fn a_folder_without_the_stub_is_not_an_install() {
        let here = std::env::temp_dir();
        assert_eq!(Install::open(&here).expect_err("temp dir").code(), Code::NotAConanInstall);
        let missing = here.join("mosaic-no-such-install");
        assert_eq!(Install::open(&missing).expect_err("missing").code(), Code::InstallUnreadable);
    }
}

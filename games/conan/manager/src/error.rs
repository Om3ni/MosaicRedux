//! Typed errors (`CLAUDE.md` §6.6): every error carries a stable code, its parameters and a
//! message for people. Callers branch on the code, never on the message.

use std::fmt;

use mosaic_core::conduit::Error as Wire;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The command line didn't parse.
    Usage,
    /// The install folder doesn't exist or can't be read.
    InstallUnreadable,
    /// The folder exists but holds no Conan stub, so it isn't a Conan install.
    NotAConanInstall,
    /// The install path is too long to name its Overwatch mutex or pipe.
    InstallPathTooLong,
    /// Another Overwatch already holds this install (`CLAUDE.md` §3: one Overwatch per install).
    OverwatchAlreadyRunning,
    /// The Overwatch's pipe couldn't be created, e.g. because another process already owns
    /// the name. The Overwatch doesn't serve under a name it can't prove is its own.
    PipeUnavailable,
    /// The Overwatch was started with administrator rights, which it refuses
    /// (`conan-lifecycle.md`, amendment of 2026-10-25, elevation).
    OverwatchElevated,
    /// The Overwatch's data folder for this install (`quarters`) can't be found, created,
    /// read or written.
    DataFolder,
    /// The install's `settings.json` exists but can't be read, or isn't valid
    /// (`standing_orders`). Never read as the defaults.
    SettingsUnreadable,
    /// `ConanSandbox\Mods\modlist.txt` exists but can't be read (`modlist`).
    ModlistUnreadable,
    /// One of Steam's manifests in the install exists but can't be read (`papers`).
    SteamManifestUnreadable,
    /// The install has no SteamCMD of its own yet (`steamcmd`).
    SteamcmdMissing,
    /// The install's SteamCMD isn't signed by Valve as Windows sees it, so it isn't run.
    SteamcmdUntrusted,
    /// SteamCMD's output doesn't say what was asked.
    SteamcmdOutput,
    /// Steam's Workshop didn't answer what was asked (`workshop`).
    WorkshopUnanswered,
    /// Windows refused to create the server's stub (`os::spawn`): the program is missing,
    /// blocked, or can't be run by this user.
    SpawnFailed,
    /// The Overwatch runs inside a Windows job that won't let its children leave, so a server
    /// it started would end with that job. A start is refused rather than spawned inside it
    /// (`conan-lifecycle.md`, amendment of 2026-11-08).
    OverwatchInJob,
    /// A slot by that name already exists; slots are never overwritten (`hold`).
    SlotExists,
    /// The name isn't one safe folder name for a slot.
    SlotNameInvalid,
    /// No slot, or none of Conan's backups, by that name.
    NoSuchSlot,
    /// A new install's folder already holds files; a fresh install never lands on top of them.
    FolderNotEmpty,
    /// A world named by path that a mount can't read: not absolute, not a `.db` file, missing,
    /// or this install's own world.
    WorldPathInvalid,
    /// A world named by path belongs to an install a Conan server is running from.
    SourceInUse,
    /// There's no world to capture.
    NoWorld,
    /// A server from the install may have the world open, or it changed while it was copied.
    WorldInUse,
    /// A Windows call failed for a reason the caller can't act on.
    OsCall,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Usage => "usage",
            Code::InstallUnreadable => "install_unreadable",
            Code::NotAConanInstall => "not_a_conan_install",
            Code::InstallPathTooLong => "install_path_too_long",
            Code::OverwatchAlreadyRunning => "overwatch_already_running",
            Code::PipeUnavailable => "pipe_unavailable",
            Code::OverwatchElevated => "overwatch_elevated",
            Code::DataFolder => "data_folder",
            Code::SettingsUnreadable => "settings_unreadable",
            Code::ModlistUnreadable => "modlist_unreadable",
            Code::SteamManifestUnreadable => "steam_manifest_unreadable",
            Code::SteamcmdMissing => "steamcmd_missing",
            Code::SteamcmdUntrusted => "steamcmd_untrusted",
            Code::SteamcmdOutput => "steamcmd_output",
            Code::WorkshopUnanswered => "workshop_unanswered",
            Code::SpawnFailed => "spawn_failed",
            Code::OverwatchInJob => "overwatch_in_job",
            Code::SlotExists => "slot_exists",
            Code::SlotNameInvalid => "slot_name_invalid",
            Code::NoSuchSlot => "no_such_slot",
            Code::WorldPathInvalid => "world_path_invalid",
            Code::FolderNotEmpty => "folder_not_empty",
            Code::SourceInUse => "source_in_use",
            Code::NoWorld => "no_world",
            Code::WorldInUse => "world_in_use",
            Code::OsCall => "os_call",
        }
    }
}

/// An Overwatch error: its `Code`, for matching in Rust, around the wire form that every
/// client receives (`mosaic_core::conduit::Error`), so code, params and message have one home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    code: Code,
    wire: Wire,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Error { code, wire: Wire::new(code.as_str(), message) }
    }

    /// A failed Windows call, with the call's name and its error number as parameters.
    pub fn os(call: &'static str, os_error: u32) -> Self {
        Error::new(Code::OsCall, format!("{call} failed (Windows error {os_error})"))
            .with("call", call)
            .with("os_error", os_error)
    }

    /// A file operation that failed: what was being done, to which path, and the OS's reason.
    pub fn file(code: Code, doing: &str, path: &std::path::Path, error: &std::io::Error) -> Self {
        Error::new(code, format!("Can't {doing} {}: {error}", path.display()))
            .with("path", path.display())
            .with_os_error(error)
    }

    pub fn with(mut self, key: &str, value: impl fmt::Display) -> Self {
        self.wire = self.wire.with(key, value);
        self
    }

    /// Adds the Windows error number behind an I/O failure, when it carries one.
    pub fn with_os_error(mut self, error: &std::io::Error) -> Self {
        self.wire = self.wire.with_os_error(error);
        self
    }

    /// The same failure restated for the caller's purpose; the parameters are kept.
    pub fn recode(mut self, code: Code, message: impl Into<String>) -> Self {
        self.code = code;
        self.wire.code = code.as_str().into();
        self.wire.message = message.into();
        self
    }

    pub fn code(&self) -> Code {
        self.code
    }

    pub fn param(&self, key: &str) -> Option<&str> {
        self.wire.params.get(key).map(String::as_str)
    }

    pub fn message(&self) -> &str {
        &self.wire.message
    }

    /// The error as a client receives it.
    pub fn wire(&self) -> &Wire {
        &self.wire
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.wire, f)
    }
}

impl std::error::Error for Error {}


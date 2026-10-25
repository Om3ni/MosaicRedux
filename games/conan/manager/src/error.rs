//! Typed errors (`CLAUDE.md` §6.6): every error carries a stable code, its parameters and a
//! message for people. Callers branch on the code, never on the message.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The command line didn't parse.
    Usage,
    /// The install folder doesn't exist or can't be read.
    InstallUnreadable,
    /// The folder exists but holds no Conan stub, so it isn't a Conan install.
    NotAConanInstall,
    /// The install path is too long to name its manager mutex.
    InstallPathTooLong,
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
            Code::OsCall => "os_call",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    code: Code,
    params: Vec<(&'static str, String)>,
    message: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Error { code, params: Vec::new(), message: message.into() }
    }

    /// A failed Windows call, with the call's name and its error number as parameters.
    pub fn os(call: &'static str, os_error: u32) -> Self {
        Error::new(Code::OsCall, format!("{call} failed (Windows error {os_error})"))
            .with("call", call)
            .with("os_error", os_error)
    }

    pub fn with(mut self, key: &'static str, value: impl fmt::Display) -> Self {
        self.params.push((key, value.to_string()));
        self
    }

    /// The same failure restated for the caller's purpose; the parameters are kept.
    pub fn recode(mut self, code: Code, message: impl Into<String>) -> Self {
        self.code = code;
        self.message = message.into();
        self
    }

    pub fn code(&self) -> Code {
        self.code
    }

    pub fn params(&self) -> &[(&'static str, String)] {
        &self.params
    }

    pub fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(name, _)| *name == key).map(|(_, value)| value.as_str())
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

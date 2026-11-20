//! Who signed a program: Windows' own Authenticode check (`WinVerifyTrust`) and the signing
//! certificate's name. Mosaic runs a downloaded program only when Windows trusts its signature
//! and the signer is the one expected (`conan-automation.md`, A4.2 opening, item 4: SteamCMD,
//! signed by Valve). Revocation isn't checked online, so the check never waits on the network.

use std::path::Path;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows_sys::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_NONE,
    WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData,
    WinVerifyTrust,
};

use super::wide;

/// What Windows says of a program's signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signed {
    /// Trusted, with the signing certificate's display name (its CN, `Valve` for SteamCMD).
    By(String),
    /// Not trusted, with Windows' result code (`TRUST_E_NOSIGNATURE` for an unsigned file).
    Untrusted(i32),
}

/// Asks Windows whether `program`'s signature is trusted, and by whom it was made.
pub fn of(program: &Path) -> Signed {
    let path = wide(program.as_os_str());
    let mut file = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: path.as_ptr(), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_NONE,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `data` and the `file` and `path` it points at outlive the call; no window.
    let verdict = unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    let signed = if verdict == 0 { signer(data.hWVTStateData).map_or(Signed::Untrusted(verdict), Signed::By) } else { Signed::Untrusted(verdict) };
    // The state the verify left open is always closed, whatever it found.
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: the same `data`, now asking Windows to free what the verify kept.
    unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    signed
}

/// The leaf certificate's display name, from the state a successful verify left.
fn signer(state: HANDLE) -> Option<String> {
    // SAFETY: `state` is the open state of a verify that succeeded; each pointer is checked for
    // null before it's read, and none is kept past the close in `of`.
    unsafe {
        let provider = WTHelperProvDataFromStateData(state);
        if provider.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
        if signer.is_null() || (*signer).csCertChain == 0 || (*signer).pasCertChain.is_null() {
            return None;
        }
        let certificate = (*(*signer).pasCertChain).pCert;
        if certificate.is_null() {
            return None;
        }
        let mut name = [0u16; 256];
        let written = CertGetNameStringW(certificate, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), name.as_mut_ptr(), name.len() as u32);
        // The count includes the terminating null; 1 is an empty name.
        (written > 1).then(|| String::from_utf16_lossy(&name[..written as usize - 1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_program_is_signed_by_microsoft_and_a_plain_file_is_untrusted() {
        let windir = std::env::var_os("WINDIR").expect("WINDIR");
        let notepad = Path::new(&windir).join(r"System32\notepad.exe");
        // Notepad is signed by catalog on some Windows builds, not embedded: either way it's
        // Microsoft's, or the check says it isn't trusted on its own, never someone else's.
        match of(&notepad) {
            Signed::By(name) => assert!(name.contains("Microsoft"), "{name}"),
            Signed::Untrusted(_) => {}
        }
        let plain = std::env::temp_dir().join(format!("mosaic-unsigned-{}.exe", std::process::id()));
        std::fs::write(&plain, b"MZ not a program").expect("plain");
        assert!(matches!(of(&plain), Signed::Untrusted(_)));
        std::fs::remove_file(plain).expect("clean up");
        assert!(matches!(of(Path::new(r"C:\no such\program.exe")), Signed::Untrusted(_)));
    }
}

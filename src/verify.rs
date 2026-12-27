//! Checks who signed a downloaded update before it is applied. Factory-owned: the same file
//! in every app (template/src/verify.rs).
//!
//! The update feed only lists checksums, so whoever can write to the feed could otherwise
//! run code on every installed copy. Every program inside the package must carry a valid
//! Authenticode signature from the publisher below.

use std::io::{Read, Seek};
use std::path::Path;

/// Common name and organisation on the Azure Trusted Signing certificate. The certificate
/// itself is renewed every few days, so the name is pinned and not the thumbprint.
const PUBLISHER: &str = "FBL Consulting Ltd";

/// Files Windows would run on their own. None belongs in one of our packages.
const SCRIPTS: &[&str] = &["bat", "cmd", "com", "scr", "msi", "ps1", "vbs", "js", "wsf", "hta", "lnk"];
const PROGRAMS: &[&str] = &["exe", "dll", "sys", "node", "cpl", "ocx"];

/// Verifies the package at `path`. `main_exe` is the file name of the running program, which
/// the package must contain. Returns the new Update.exe (the package's `Squirrel.exe`), taken
/// from the bytes that were verified.
pub fn verify_package(path: &Path, main_exe: &str) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let work = std::env::temp_dir().join(format!("highbough-verify-{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = check_entries(file, &work, main_exe);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn check_entries(file: impl Read + Seek, work: &Path, main_exe: &str) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut update_exe = None;
    let mut found_main = false;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let leaf = name.rsplit('/').next().unwrap_or_default().to_string();
        // Windows ignores trailing dots and spaces, so "a.exe." runs as a.exe.
        let leaf = leaf.trim_end_matches(['.', ' ']);
        let ext = leaf.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        if SCRIPTS.contains(&ext.as_str()) {
            return Err(format!("unexpected script in package: {name}"));
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if !PROGRAMS.contains(&ext.as_str()) && !bytes.starts_with(b"MZ") {
            continue;
        }
        // Our own file name, never the one in the package.
        let copy = work.join(format!("{i}.exe"));
        std::fs::write(&copy, &bytes).map_err(|e| e.to_string())?;
        verify_file(&copy).map_err(|e| format!("{name}: {e}"))?;
        if name.starts_with("lib/") && leaf.eq_ignore_ascii_case(main_exe) {
            found_main = true;
        }
        if name.starts_with("lib/") && leaf == "Squirrel.exe" {
            update_exe = Some(bytes);
        }
    }
    if !found_main {
        return Err(format!("{main_exe} is not in the package"));
    }
    update_exe.ok_or_else(|| "no Squirrel.exe in the package".to_string())
}

/// Ok only if Windows trusts the file's embedded signature and the signer is [`PUBLISHER`].
fn verify_file(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{HANDLE, HWND};
    use windows::Win32::Security::Cryptography::{CERT_NAME_ATTR_TYPE, CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW, szOID_ORGANIZATION_NAME};
    use windows::Win32::Security::WinTrust::*;
    use windows::core::PCWSTR;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `data`, `file` and `wide` outlive both calls; the signer pointers come from the
    // state of the first call and are only read before the second one closes it.
    unsafe {
        let status = WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
        let signer = if status == 0 { signer_names(data.hWVTStateData) } else { None };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
        if status != 0 {
            return Err(format!("signature not valid (0x{:08X})", status as u32));
        }
        return match signer {
            Some((name, org)) if name == PUBLISHER && org == PUBLISHER => Ok(()),
            Some((name, _)) => Err(format!("signed by {name}, not by {PUBLISHER}")),
            None => Err("no signer".to_string()),
        };
    }

    unsafe fn signer_names(state: HANDLE) -> Option<(String, String)> {
        unsafe {
            let provider = WTHelperProvDataFromStateData(state);
            if provider.is_null() {
                return None;
            }
            let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
            if signer.is_null() {
                return None;
            }
            let cert = WTHelperGetProvCertFromChain(signer, 0);
            if cert.is_null() || (*cert).pCert.is_null() {
                return None;
            }
            let read = |kind: u32, para: Option<*const core::ffi::c_void>| {
                let mut buf = [0u16; 256];
                let len = CertGetNameStringW((*cert).pCert, kind, 0, para, Some(&mut buf)) as usize;
                String::from_utf16_lossy(&buf[..len.saturating_sub(1)])
            };
            Some((
                read(CERT_NAME_SIMPLE_DISPLAY_TYPE, None),
                read(CERT_NAME_ATTR_TYPE, Some(szOID_ORGANIZATION_NAME.0.cast())),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn package(files: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        let mut out = zip.finish().unwrap();
        out.set_position(0);
        out
    }

    fn check(files: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
        let work = std::env::temp_dir().join(format!("highbough-verify-test-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(&work).unwrap();
        let result = check_entries(package(files), &work, "app.exe");
        let _ = std::fs::remove_dir_all(&work);
        result
    }

    #[test]
    fn rejects_an_unsigned_program() {
        let exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let err = check(&[("lib/app/app.exe", &exe)]).unwrap_err();
        assert!(err.contains("signature not valid"), "{err}");
    }

    #[test]
    fn rejects_a_program_hidden_under_another_name() {
        let err = check(&[("lib/app/data.txt", b"MZ not really")]).unwrap_err();
        assert!(err.contains("signature not valid"), "{err}");
    }

    #[test]
    fn rejects_scripts_and_a_package_without_the_app() {
        assert!(check(&[("lib/app/run.cmd.", b"echo")]).unwrap_err().contains("script"));
        assert!(check(&[("app.nuspec", b"<x/>")]).unwrap_err().contains("not in the package"));
    }

    /// Someone else's valid signature is not ours.
    #[test]
    fn rejects_another_publisher() {
        let other = Path::new(r"C:\Program Files\dotnet\dotnet.exe");
        if other.exists() {
            let err = verify_file(other).unwrap_err();
            assert!(err.contains("not by FBL Consulting Ltd"), "{err}");
        }
    }

    /// Accepts a real signed program. Set SIGNED_EXE to one of ours.
    #[test]
    #[ignore]
    fn accepts_our_signature() {
        verify_file(Path::new(&std::env::var("SIGNED_EXE").expect("SIGNED_EXE"))).unwrap();
    }

    /// Run by the release workflow on the package it has just built, so a release that
    /// installed copies would refuse is never published.
    #[test]
    #[ignore]
    fn accepts_the_release_package() {
        let package = std::env::var("VERIFY_PACKAGE").expect("VERIFY_PACKAGE");
        let main_exe = std::env::var("VERIFY_MAIN_EXE").expect("VERIFY_MAIN_EXE");
        verify_package(Path::new(&package), &main_exe).unwrap();
    }
}

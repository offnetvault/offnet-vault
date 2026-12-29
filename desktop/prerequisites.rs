//! Inspect only fixed system filenames. Never execute a candidate DLL or
//! search the working directory, user profile, library or PATH.
use std::{
    ffi::OsString,
    fmt,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;

const REQUIRED: [&str; 3] = ["VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "MSVCP140.dll"];
const PAGE: &str = "https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist";

#[derive(Clone, Debug)]
pub(crate) struct Unavailable(String);

impl fmt::Display for Unavailable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "Vault needs the free Microsoft Visual C++ runtime, and this PC does not have all of it.\n\n{}\n\nGet it from Microsoft. Open this page in your browser, choose the X64 file and install it:\n{PAGE}\n\nThen try again. On a work or school PC, ask the administrator. Vault downloaded nothing. Do not copy single DLL files into Vault.",
            self.0
        )
    }
}
impl std::error::Error for Unavailable {}

fn system_directory() -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    // SAFETY: Windows writes at most the supplied number of UTF-16 units.
    let count = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if count == 0 || count >= buf.len() {
        return None;
    }
    let dir = PathBuf::from(OsString::from_wide(&buf[..count]));
    dir.is_absolute().then_some(dir)
}

// This is a file and architecture check only. It does not establish the
// version, signature or presence of individual exported functions.
fn x64_library(input: &mut (impl Read + Seek)) -> io::Result<bool> {
    let mut dos = [0u8; 64];
    input.read_exact(&mut dos)?;
    if &dos[..2] != b"MZ" {
        return Ok(false);
    }
    let offset = u32::from_le_bytes(dos[60..64].try_into().unwrap());
    if offset < 64 {
        return Ok(false);
    }
    input.seek(SeekFrom::Start(offset.into()))?;
    let mut head = [0u8; 26];
    input.read_exact(&mut head)?;
    Ok(&head[..6] == b"PE\0\0\x64\x86" && head[23] & 0x20 != 0 && head[24..] == [0x0b, 0x02])
}

fn inspect(path: &Path) -> io::Result<bool> {
    let mut f = File::options()
        .read(true)
        .custom_flags(0x00200000)
        .open(path)?;
    let m = f.metadata()?;
    if !m.is_file() || m.file_attributes() & 0x400 != 0 {
        return Ok(false);
    }
    x64_library(&mut f)
}

fn evaluate(mut probe: impl FnMut(&str) -> io::Result<bool>) -> Result<(), Unavailable> {
    let mut issues = Vec::new();
    for name in REQUIRED {
        let reason = match probe(name) {
            Ok(true) => continue,
            Ok(false) => "not a regular x64 DLL",
            Err(err) if err.kind() == io::ErrorKind::NotFound => "not found",
            Err(_) => "could not be read",
        };
        issues.push(format!("{name}  —  {reason}"));
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(Unavailable(issues.join("\n")))
    }
}

pub(crate) fn check() -> Result<(), Unavailable> {
    let dir = system_directory()
        .ok_or_else(|| Unavailable("Windows could not identify its system folder.".into()))?;
    evaluate(|name| inspect(&dir.join(name)))
}

#[cfg(feature = "private-setup")]
#[allow(dead_code)] // the desktop target can also be compiled with all features
pub(crate) fn missing_fixture() -> Result<(), Unavailable> {
    evaluate(|name| {
        if name == "MSVCP140.dll" {
            Err(io::ErrorKind::NotFound.into())
        } else {
            Ok(true)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn checks_the_dll_header_before_launch() {
        let mut bytes = vec![0u8; 90];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 64;
        bytes[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        bytes[87] = 0x20;
        bytes[88..].copy_from_slice(&[0x0b, 0x02]);
        assert!(x64_library(&mut Cursor::new(&bytes)).unwrap());
        for index in [0, 60, 64, 68, 69, 87, 88, 89] {
            let mut invalid = bytes.clone();
            invalid[index] = 0;
            assert!(!x64_library(&mut Cursor::new(invalid)).unwrap_or(false));
        }
        assert!(x64_library(&mut Cursor::new(&bytes[..72])).is_err());
    }

    #[test]
    fn reports_every_problem_without_recommending_browser_fallback() {
        assert!(evaluate(|_| Ok(true)).is_ok());
        let failure = evaluate(|name| match name {
            "VCRUNTIME140.dll" => Err(io::ErrorKind::NotFound.into()),
            "VCRUNTIME140_1.dll" => Err(io::ErrorKind::PermissionDenied.into()),
            _ => Ok(false),
        })
        .unwrap_err()
        .to_string();
        assert!(failure.contains("VCRUNTIME140.dll  —  not found"));
        assert!(failure.contains("VCRUNTIME140_1.dll  —  could not be read"));
        assert!(failure.contains("MSVCP140.dll  —  not a regular x64 DLL"));
        assert!(!failure.contains("Open Vault.cmd"));
        // Say where to get it. The link stays on a line of its own.
        assert!(PAGE.starts_with("https://learn.microsoft.com/"));
        assert!(failure.contains(&format!("\n{PAGE}\n")) && failure.contains("X64"));
        for missing in REQUIRED {
            let error = evaluate(|name| {
                if name == missing {
                    Err(io::ErrorKind::NotFound.into())
                } else {
                    Ok(true)
                }
            })
            .unwrap_err();
            assert!(error.to_string().contains(missing));
            assert_eq!(error.to_string().matches(".dll").count(), 1);
        }
    }
}

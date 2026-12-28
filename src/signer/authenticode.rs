//! Cache-only Windows signature inspection shared by Vault and the release check.
use std::{fs::File, path::Path};

pub(crate) struct Signing {
    pub(crate) name: String,
    pub(crate) fingerprint: String,
    pub(crate) time_ok: bool,
}

#[cfg(all(windows, target_env = "msvc"))]
pub(crate) fn windows_check(file: &File, path: &Path) -> std::result::Result<Signing, u32> {
    use std::os::windows::{ffi::OsStrExt, io::AsRawHandle};
    unsafe extern "C" {
        fn vault_authenticode(
            file: std::os::windows::io::RawHandle,
            path: *const u16,
            sha256: *mut u8,
            display: *mut u16,
            capacity: u32,
            valid: *mut i32,
        ) -> i32;
    }
    let filename: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut sha = [0u8; 32];
    let mut name = [0u16; 512];
    let mut time = 1;
    // SAFETY: the open file and nul-terminated path live through the synchronous call.
    // The shim writes 32 fingerprint bytes, at most 512 UTF-16 units and a LONG.
    let status = unsafe {
        vault_authenticode(
            file.as_raw_handle(),
            filename.as_ptr(),
            sha.as_mut_ptr(),
            name.as_mut_ptr(),
            name.len() as u32,
            &mut time,
        )
    };
    if status != 0 {
        return Err(status as u32);
    }
    let end = name.iter().position(|&v| v == 0).unwrap_or(name.len());
    Ok(Signing {
        name: String::from_utf16_lossy(&name[..end]),
        fingerprint: hex::encode(sha),
        time_ok: time == 0,
    })
}

#[cfg(not(all(windows, target_env = "msvc")))]
pub(crate) fn windows_check(_file: &File, _path: &Path) -> std::result::Result<Signing, u32> {
    Err(0x800b0003)
}

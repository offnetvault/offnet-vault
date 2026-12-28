//! Local drive matching and optional Windows metadata. Do not expose PnP IDs.
use crate::catalog::{Catalog, plain};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn matches(root: &Path) -> bool {
    plain(root)
        .and_then(|_| plain(&root.join("Kit")))
        .and_then(|_| plain(&root.join("Kit/catalog.json")))
        .and_then(|_| Catalog::ensure_root(root))
        .is_ok()
}
pub fn select(candidates: impl Iterator<Item = PathBuf>) -> Result<PathBuf> {
    let mut valid = candidates.filter(|x| matches(x));
    let first = valid.next();
    ensure!(
        valid.next().is_none(),
        "Multiple archives found. Use --root to select one."
    );
    first.ok_or_else(|| anyhow::anyhow!(r"Use --root DRIVE:\OfflineVault"))
}
pub fn info(s: &crate::runtime::Shared) -> Result<Value> {
    #[cfg(windows)]
    if let Ok(letter) = crate::backup::source_drive(s)
        && !s.temporary
    {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Drive information is already being checked."))?;
        if let Some(report) = windows::inspect(letter) {
            return Ok(report);
        }
    }
    let _ = s;
    Ok(json!({"message":"Windows drive details are unavailable. File checks still work."}))
}

#[cfg(windows)]
mod windows {
    use serde_json::{Value, json};
    use std::{
        os::windows::process::CommandExt,
        path::PathBuf,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        System::IO::DeviceIoControl,
    };

    pub(super) fn inspect(letter: char) -> Option<Value> {
        if !letter.is_ascii_uppercase() {
            return None;
        }
        let sys =
            PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\WindowsPowerShell\v1.0");
        let mut child = Command::new(sys.join("powershell.exe"))
            .current_dir(&sys)
            .env("PSModulePath", sys.join("Modules"))
            .env("VAULT_VOLUME", letter.to_string())
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("../native/drive.ps1"),
            ])
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(None) if started.elapsed() < Duration::from_secs(12) => {
                    std::thread::sleep(Duration::from_millis(70))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        let raw: Value = serde_json::from_slice(&child.wait_with_output().ok()?.stdout).ok()?;
        let (link, limited) = usb(&raw).unwrap_or(("", false));
        Some(
            json!({"bus":raw["bus"].as_str()?,"health":raw["health"],"model":raw["model"],"link":link,"limited":limited}),
        )
    }
    struct Hub(HANDLE);
    impl Drop for Hub {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    impl Hub {
        fn query(&self, request: u32, data: &mut [u8]) -> Option<usize> {
            if !matches!(request, 274 | 279) {
                return None;
            }
            let len = data.len() as u32;
            let ptr = data.as_mut_ptr().cast();
            let mut n = 0;
            // Synchronous, buffered USB connection info EX or EX_V2. No disk handle is opened.
            let success = unsafe {
                DeviceIoControl(
                    self.0,
                    (0x22 << 16) | (request << 2),
                    ptr,
                    len,
                    ptr,
                    len,
                    &mut n,
                    std::ptr::null_mut(),
                )
            };
            (success != 0 && n <= len).then_some(n as usize)
        }
    }
    fn usb(v: &Value) -> Option<(&'static str, bool)> {
        if v["bus"] != "USB" {
            return None;
        }
        let parent = v["parent"].as_str()?;
        let port = u8::try_from(v["port"].as_u64()?).ok()?;
        let vendor = u16::try_from(v["vendor"].as_u64()?).ok()?;
        let product = u16::try_from(v["product"].as_u64()?).ok()?;
        if port == 0
            || !parent.starts_with("USB\\")
            || !parent
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"\\&_-".contains(&b))
        {
            return None;
        }
        let name = format!(
            r"\\?\{}#{{f18a0e88-c30c-11d0-8815-00a0c906bed8}}",
            parent.replace('\\', "#")
        )
        .encode_utf16()
        .chain([0])
        .collect::<Vec<_>>();
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let hub = Hub(handle);
        let mut descriptor = [0u8; 4096];
        descriptor[0] = port;
        let n = hub.query(274, &mut descriptor)?;
        let mut extended = [0u8; 16];
        extended[0] = port;
        extended[4] = 16;
        extended[8] = 4;
        let flags = (hub.query(279, &mut extended) == Some(16) && extended[0] == port)
            .then_some(extended[12]);
        classify(&descriptor[..n], port, vendor, product, flags)
    }
    fn classify(
        d: &[u8],
        port: u8,
        vendor: u16,
        product: u16,
        flags: Option<u8>,
    ) -> Option<(&'static str, bool)> {
        if d.len() < 35
            || d[0] != port
            || d[12..14] != vendor.to_le_bytes()
            || d[14..16] != product.to_le_bytes()
            || d[24] != 0
            || d[31..35] != 1u32.to_le_bytes()
        {
            return None;
        }
        let flags = flags.unwrap_or_default();
        if flags & 4 != 0 {
            return Some(("SuperSpeedPlus", false));
        }
        if flags & 1 != 0 || d[23] == 3 {
            return Some(("SuperSpeed", false));
        }
        let speed = ["Low speed", "Full speed", "High speed (USB 2.0)"].get(d[23] as usize)?;
        Some((*speed, flags & 2 != 0))
    }
    #[test]
    fn slower_link_needs_a_matching_connected_device_and_capability() {
        let mut d = [0u8; 35];
        d[0] = 5;
        d[12] = 10;
        d[14] = 11;
        d[31] = 1;
        d[23] = 2;
        assert!(classify(&d, 5, 10, 11, Some(2)).unwrap().1);
        assert!(!classify(&d, 5, 10, 11, None).unwrap().1);
        assert_eq!(
            classify(&d, 5, 10, 11, Some(3)),
            Some(("SuperSpeed", false))
        );
        assert_eq!(classify(&d, 5, 10, 12, Some(2)), None);
        assert_eq!(classify(&d[..10], 5, 10, 11, Some(2)), None);
        d[31] = 0;
        assert_eq!(classify(&d, 5, 10, 11, Some(2)), None);
    }
}
#[test]
fn only_one_matching_archive_is_accepted() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = dir.path().join("A");
    let second = dir.path().join("B");
    let candidates = || [first.clone(), second.clone()].into_iter();
    assert!(select(candidates()).is_err());
    for drive in candidates() {
        std::fs::create_dir_all(drive.join("Kit"))?;
        std::fs::write(
            drive.join("Kit/catalog.json"),
            include_bytes!("../assets/catalog.json"),
        )?;
        if drive == first {
            assert_eq!(select(candidates())?, first)
        }
    }
    assert!(select(candidates()).is_err());
    Ok(())
}

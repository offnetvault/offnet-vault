//! Desktop delivery is driven by the private child pipe, never by webpage text.
use windows::{
    Win32::{
        Foundation::HWND,
        System::Diagnostics::Debug::MessageBeep,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_REALTIME, NIF_TIP, NIIF_INFO, NIIF_NOSOUND,
                NIIF_RESPECT_QUIET_TIME, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::*,
        },
    },
    core::PCWSTR,
};

pub const TRAY: u32 = WM_APP + 18;
pub const EXPIRE: usize = 43;

#[derive(Clone, Copy, Debug)]
pub struct Alert {
    seq: i64,
    verify: bool,
    error: bool,
    pub flash: bool,
    banner: bool,
    sound: bool,
}
impl Alert {
    pub fn parse(line: &str) -> Option<Self> {
        let mut words = line.split(' ');
        if words.next()? != "VAULT_ALERT" {
            return None;
        }
        let seq = words.next()?.parse::<i64>().ok()?;
        let verify = match words.next()? {
            "verify" => true,
            "download" => false,
            _ => return None,
        };
        let error = match words.next()? {
            "error" => true,
            "done" => false,
            _ => return None,
        };
        let flags = words.next()?.parse::<u8>().ok()?;
        if seq <= 0 || !(1..=7).contains(&flags) || words.next().is_some() {
            return None;
        }
        Some(Self {
            seq,
            verify,
            error,
            flash: flags & 1 != 0,
            banner: flags & 2 != 0,
            sound: flags & 4 != 0,
        })
    }
    pub fn should_show(&self, last: &mut i64, background: bool) -> bool {
        if self.seq <= *last {
            return false;
        }
        *last = self.seq;
        background
    }
    fn text(&self) -> &'static str {
        match (self.verify, self.error) {
            (true, true) => "Verification needs attention. Open the bell for details.",
            (true, false) => "Verification finished. Open the bell for the report.",
            (false, true) => "A download needs attention. Open the bell for details.",
            (false, false) => "Download finished. Open the bell for the report.",
        }
    }
    fn banner_data(&self, hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data = identity(hwnd);
        data.uFlags = NIF_INFO | NIF_REALTIME;
        data.dwInfoFlags = NIIF_NOSOUND
            | NIIF_RESPECT_QUIET_TIME
            | if self.error { NIIF_WARNING } else { NIIF_INFO };
        write_label(&mut data.szInfoTitle, "Offline Vault");
        write_label(&mut data.szInfo, self.text());
        data
    }
    pub fn deliver(&self, hwnd: HWND) {
        unsafe {
            if self.flash {
                let _ = FlashWindowEx(&FLASHWINFO {
                    cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                    hwnd,
                    dwFlags: FLASHW_TRAY,
                    uCount: 3,
                    dwTimeout: 0,
                });
            }
            if self.sound {
                let _ = MessageBeep(if self.error {
                    MB_ICONWARNING
                } else {
                    MB_ICONINFORMATION
                });
            }
            if self.banner {
                let Ok(module) = GetModuleHandleW(None) else {
                    return;
                };
                let Ok(icon) =
                    LoadIconW(Some(module.into()), PCWSTR(std::ptr::without_provenance(1)))
                else {
                    return;
                };
                let mut data = identity(hwnd);
                data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                data.hIcon = icon;
                data.uCallbackMessage = TRAY;
                write_label(&mut data.szTip, "Offline Vault");
                let _ = Shell_NotifyIconW(NIM_ADD, &data);
                if !Shell_NotifyIconW(NIM_MODIFY, &self.banner_data(hwnd)).as_bool()
                    || SetTimer(Some(hwnd), EXPIRE, 45000, None) == 0
                {
                    clear(hwnd)
                }
            }
        }
    }
}
fn write_label(target: &mut [u16], text: &str) {
    let count = target.len() - 1;
    for (p, c) in target.iter_mut().take(count).zip(text.encode_utf16()) {
        *p = c
    }
}
fn identity(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}
pub fn clear(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), EXPIRE);
        let _ = Shell_NotifyIconW(NIM_DELETE, &identity(hwnd));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_private_signals_only() {
        for invalid in [
            "VAULT_FINISHED",
            "VAULT_ALERT 1 verify done 0",
            "VAULT_ALERT 0 verify done 3",
            "VAULT_ALERT 1 pause error 1",
            "VAULT_ALERT 1 verify error 8",
            "VAULT_ALERT 1 verify done 2 filename",
            "VAULT_ALERT 1 verify skipped 2",
        ] {
            assert!(Alert::parse(invalid).is_none())
        }
        let item = Alert::parse("VAULT_ALERT 5 download error 6").unwrap();
        assert!(!item.flash && item.banner && item.sound);
        let data = item.banner_data(HWND::default());
        assert!(data.dwInfoFlags.contains(NIIF_NOSOUND));
        assert!(data.dwInfoFlags.contains(NIIF_RESPECT_QUIET_TIME));
        assert!(data.uFlags.contains(NIF_REALTIME));
        assert_eq!(
            String::from_utf16_lossy(&data.szInfo).trim_end_matches('\0'),
            "A download needs attention. Open the bell for details."
        );
    }
    #[test]
    fn no_duplicate_or_foreground_replay() {
        let mut last = 0;
        let event = Alert::parse("VAULT_ALERT 17 verify done 1").unwrap();
        assert!(!event.should_show(&mut last, false));
        assert!(!event.should_show(&mut last, true));
        let next = Alert::parse("VAULT_ALERT 18 download done 2").unwrap();
        assert!(next.should_show(&mut last, true));
        assert!(!next.should_show(&mut last, true));
        assert!(!event.should_show(&mut last, true));
    }
}

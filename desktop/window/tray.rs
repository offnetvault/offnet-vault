//! Taskbar flash, sound and banner for a finished job on Windows.
use crate::alerts::Alert;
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

impl Alert {
    fn banner_data(&self, hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data = identity(hwnd);
        data.uFlags = NIF_INFO | NIF_REALTIME;
        data.dwInfoFlags = NIIF_NOSOUND
            | NIIF_RESPECT_QUIET_TIME
            | if self.error { NIIF_WARNING } else { NIIF_INFO };
        write_label(&mut data.szInfoTitle, "OffNet Vault");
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
                write_label(&mut data.szTip, "OffNet Vault");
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

#[test]
fn banner_is_quiet_and_current() {
    let item = Alert::parse("VAULT_ALERT 5 download error 6").unwrap();
    let data = item.banner_data(HWND::default());
    assert!(data.dwInfoFlags.contains(NIIF_NOSOUND));
    assert!(data.dwInfoFlags.contains(NIIF_RESPECT_QUIET_TIME));
    assert!(data.uFlags.contains(NIF_REALTIME));
    assert_eq!(
        String::from_utf16_lossy(&data.szInfo).trim_end_matches('\0'),
        item.text()
    );
}

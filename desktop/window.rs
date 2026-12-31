use crate::{
    browser::Browser,
    checks,
    engine::{Service, Signal},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    cell::RefCell,
    path::PathBuf,
    time::{Duration, Instant},
};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, ICoreWebView2Controller,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, w},
};

mod closing;
#[cfg(test)]
mod links_test;
#[cfg(test)]
mod prompt_test;
#[cfg(test)]
mod reader_test;
#[cfg(test)]
mod save_tests;
mod tray;

const CLOSE_REQUEST: u32 = WM_APP + 17;
const POLL: usize = 42;
thread_local! {
    static CONTROL: RefCell<Option<ICoreWebView2Controller>>=const {RefCell::new(None)};
}
fn with_controller(f: impl FnOnce(ICoreWebView2Controller)) {
    if let Some(c) = CONTROL.with(|slot| slot.borrow().clone()) {
        f(c)
    }
}

pub fn alert(parent: Option<HWND>, text: &str) {
    unsafe {
        MessageBoxW(
            parent,
            &HSTRING::from(text),
            w!("OffNet Vault"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

// Say why Vault could not start or had to stop.
pub fn explain(e: &anyhow::Error) {
    let mut text = format!("{e:#}");
    // Windows copies this box with Ctrl+C. Say so when it holds a web address.
    if e.is::<crate::prerequisites::Unavailable>() {
        text.push_str("\n\nTo copy this message, press Ctrl+C.");
    }
    // The Vault window has already closed and left a request to quit. Windows
    // would close this message as well, before anyone could see it.
    unsafe {
        let mut quit = MSG::default();
        while PeekMessageW(&mut quit, None, WM_QUIT, WM_QUIT, PM_REMOVE).as_bool() {}
    }
    alert(None, &text)
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CLOSE => {
                let _ = PostMessageW(Some(hwnd), CLOSE_REQUEST, WPARAM(0), LPARAM(0));
            }
            tray::TRAY => {
                if matches!(
                    l.0 as u32,
                    WM_LBUTTONUP | windows::Win32::UI::Shell::NIN_BALLOONUSERCLICK
                ) {
                    if IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(hwnd);
                    tray::clear(hwnd);
                }
            }
            WM_TIMER if w.0 == tray::EXPIRE => tray::clear(hwnd),
            WM_DESTROY => {
                tray::clear(hwnd);
                PostQuitMessage(0)
            }
            WM_SIZE => with_controller(|c| {
                let visible = w.0 != SIZE_MINIMIZED as usize;
                let _ = c.SetIsVisible(visible);
                let mut r = RECT::default();
                if visible && GetClientRect(hwnd, &mut r).is_ok() {
                    let _ = c.SetBounds(r);
                }
            }),
            WM_MOVE => with_controller(|c| {
                let _ = c.NotifyParentWindowPositionChanged();
            }),
            WM_SETFOCUS => with_controller(|c| {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }),
            WM_DPICHANGED => {
                // Windows supplies the requested physical window rectangle.
                if let Some(r) = (l.0 as *const RECT).as_ref() {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
            }
            WM_GETMINMAXINFO => {
                if let Some(info) = (l.0 as *mut MINMAXINFO).as_mut() {
                    info.ptMinTrackSize.x = 400;
                    info.ptMinTrackSize.y = 440;
                }
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        LRESULT(0)
    }
}
struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        CONTROL.with(|slot| {
            slot.borrow_mut().take();
        });
        unsafe {
            let _ = KillTimer(Some(self.0), POLL);
            let _ = DestroyWindow(self.0);
        }
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn create(class: PCWSTR, preview: bool) -> Result<Window> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            lpszClassName: class,
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            hIcon: LoadIconW(Some(module.into()), PCWSTR(std::ptr::without_provenance(1)))?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        ensure!(
            RegisterClassW(&wc) != 0,
            "Could not register the desktop window"
        );
        let scale = GetDpiForSystem() as i32;
        let sx = GetSystemMetrics(SM_CXSCREEN);
        let sy = GetSystemMetrics(SM_CYSCREEN);
        let width = (1350 * scale / 96).min(sx * 94 / 100);
        let height = (930 * scale / 96).min(sy * 88 / 100);
        let title = if preview {
            w!("OffNet Vault  ·  Offline preview")
        } else {
            w!("OffNet Vault")
        };
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            title,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            (sx - width) / 2,
            (sy - height) / 2 - 12,
            width,
            height,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        let dark = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            4,
        );
        Ok(Window(hwnd))
    }
}
fn restore_display(
    hwnd: HWND,
    browser: Browser,
    child: &mut Service,
    test: bool,
) -> Result<Browser> {
    // Retain the original service and profile lock. Never replay a POST,
    // a previously open book, a draft or a download approval.
    let profile = browser.profile.clone();
    CONTROL.with(|slot| slot.borrow_mut().take());
    drop(browser);
    let fresh = Browser::create(hwnd, &profile)?;
    child.ensure_running()?;
    fresh.open(child, test)?;
    CONTROL.with(|slot| *slot.borrow_mut() = Some(fresh.controller.clone()));
    unsafe {
        let mut text = [0u16; 128];
        let len = GetWindowTextW(hwnd, &mut text) as usize;
        let title = String::from_utf16_lossy(&text[..len]);
        let _ = SetWindowTextW(
            hwnd,
            &HSTRING::from(format!(
                "{title}  ·  Display restored. Check unsaved changes."
            )),
        );
        if IsIconic(hwnd).as_bool() {
            let _ = fresh.controller.SetIsVisible(false);
        } else if GetForegroundWindow() == hwnd {
            let _ = fresh
                .controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }
    Ok(fresh)
}

fn event_loop(
    hwnd: HWND,
    mut browser: Browser,
    mut child: Service,
    test: bool,
    reader: bool,
    welcome: Option<&[&str]>,
) -> Result<()> {
    let steps = welcome.unwrap_or(checks::steps(reader));
    let count = steps.len();
    let mut close_check = None;
    let mut closing = false;
    let mut recovered = false;
    let mut last_alert = 0;
    let start = Instant::now();
    let mut phase = 0;
    unsafe {
        ensure!(
            SetTimer(Some(hwnd), POLL, 200, None) != 0,
            "Could not initialize the window timer"
        );
        if !test {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = browser
                .controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
        loop {
            let mut msg = MSG::default();
            match GetMessageW(&mut msg, None, 0, 0).0 {
                -1 => bail!("Window message loop stopped unexpectedly"),
                0 => break,
                _ => {}
            }
            if msg.hwnd == hwnd && msg.message == CLOSE_REQUEST {
                if !closing && close_check.is_none() {
                    close_check = Some(closing::Check::start(hwnd, &browser));
                }
                continue;
            }
            if msg.hwnd == hwnd && msg.message == WM_TIMER && msg.wParam.0 == POLL {
                match child.poll()? {
                    Signal::Done => break,
                    Signal::RequestClose => {
                        if !closing && close_check.is_none() {
                            close_check = Some(closing::Check::start(hwnd, &browser));
                        }
                    }
                    Signal::Finished(alert) => {
                        if alert.should_show(
                            &mut last_alert,
                            !test && !closing && GetForegroundWindow() != hwnd,
                        ) {
                            alert.deliver(hwnd);
                            #[cfg(test)]
                            if alert.flash {
                                TRAY_REQUESTED.set(true);
                            }
                        }
                    }
                    Signal::Busy => {
                        ensure!(!test, "Unexpected active work during preview");
                        close_check = None;
                        closing = false;
                        alert(Some(hwnd), checks::BUSY)
                    }
                    Signal::Closing => {
                        // Keep input disabled until the service has actually exited.
                        let _ = SetWindowTextW(hwnd, w!("Closing OffNet Vault…"));
                    }
                    Signal::Running => {}
                }
                if browser.display_lost() && !closing {
                    close_check = None;
                    ensure!(!recovered, checks::DISPLAY_TWICE);
                    recovered = true;
                    browser = restore_display(hwnd, browser, &mut child, test)
                        .context("The display could not reopen. Restart OffNet Vault and check Downloads. Unsaved changes may be lost.")?;
                    continue;
                }
                if !closing && let Some(check) = close_check.as_mut() {
                    match check.poll(&browser, test)? {
                        closing::Decision::Wait => {}
                        closing::Decision::Stay => close_check = None,
                        closing::Decision::Close => {
                            child.request_close()?;
                            closing = true;
                        }
                    }
                }
                if test {
                    if start.elapsed() > Duration::from_secs(22) {
                        let detail=browser.test_screen(r#"[location.href,document.readyState,document.title,typeof state,document.querySelectorAll('#shelf .card').length,document.querySelector('#shelf')?.textContent.slice(0,160),document.body?.innerText.slice(0,130)]"#)?;
                        bail!("Window self-test timed out at step {phase} ({detail})")
                    }
                    if phase < count && browser.test_screen(steps[phase])? == true {
                        phase += 1;
                        if phase == count {
                            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                        }
                    }
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    if test {
        ensure!(
            phase == count && closing,
            "Self-test ended before clean shutdown"
        );
        if welcome.is_some() {
            return Ok(());
        }
        checks::passed(reader);
    }
    Ok(())
}
// Leave the pre-0.46.7 browser folders alone, including on rollback.
// WebView2 still needs a writable runtime folder even in private mode.
fn browser_folder(local: &std::path::Path, preview: bool) -> PathBuf {
    local.join("OffNetVault").join(if preview {
        "PrivatePreviewWebView"
    } else {
        "PrivateDesktopWebView"
    })
}

pub fn launch(preview: bool, test: bool, reader: bool) -> Result<()> {
    let class = if test {
        w!("OffNetVault.Check")
    } else if preview {
        w!("OffNetVault.Preview")
    } else {
        w!("OffNetVault.Desktop")
    };
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if !test && let Ok(hwnd) = FindWindowW(class, PCWSTR::null()) {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let scratch = if test {
        Some(tempfile::Builder::new().prefix("ov-window-").tempdir()?)
    } else {
        None
    };
    let profile = if let Some(dir) = &scratch {
        dir.path().join("WebView")
    } else {
        let local =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").context("No local app data folder")?);
        browser_folder(&local, preview)
    };
    std::fs::create_dir_all(&profile)?;
    if reader && let Some(dir) = &scratch {
        crate::engine::copy_sample(dir.path())?;
    }
    let window = create(class, preview)?;
    let hwnd = window.0;
    let browser = Browser::create(hwnd, &profile)?;
    CONTROL.with(|slot| *slot.borrow_mut() = Some(browser.controller.clone()));
    let child = Service::launch(preview, scratch.as_ref().map(|d| d.path()))?;
    browser.open(&child, test)?;
    event_loop(hwnd, browser, child, test, reader, None)
}

// Interactive acceptance uses a separate window class and disposable catalog,
// settings and WebView. Nothing in this test is available from the launcher.
#[cfg(test)]
thread_local! {
    static TRAY_REQUESTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[test]
#[ignore = "Interactive Windows check with a temporary copy of the public Python manual"]
fn interactive_acceptance() -> Result<()> {
    let dir = tempfile::Builder::new().prefix("ov-display-").tempdir()?;
    crate::engine::copy_sample(dir.path())?;
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OffNetVault.Acceptance"), false)?;
    let hwnd = window.0;
    unsafe { SetWindowTextW(hwnd, w!("OffNet Vault - Disposable offline test"))? };
    let browser = Browser::create(hwnd, &dir.path().join("WebView"))?;
    CONTROL.with(|slot| *slot.borrow_mut() = Some(browser.controller.clone()));
    let child = Service::fixture(&dir, false, false)?;
    println!(
        "Temporary offline library at {}. Enable taskbar flashes in the bell before testing.",
        child.origin
    );
    browser.open(&child, true)?;
    event_loop(hwnd, browser, child, false, false, None)?;
    CONTROL.with(|slot| *slot.borrow_mut() = None);
    drop(window);
    ensure!(
        TRAY_REQUESTED.get(),
        "No background completion alert requested"
    );
    Ok(())
}

#[cfg(test)]
fn first_run(restore: bool) -> Result<()> {
    // Real WebView, service, local paths and pipe. Only temporary folders.
    let dir = tempfile::Builder::new().prefix("ov-setup-").tempdir()?;
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(
        if restore {
            w!("OffNetVault.RestoreTest")
        } else {
            w!("OffNetVault.WelcomeTest")
        },
        false,
    )?;
    let hwnd = window.0;
    let browser = Browser::create(hwnd, &dir.path().join("WebView"))?;
    CONTROL.with(|s| *s.borrow_mut() = Some(browser.controller.clone()));
    let child = Service::fixture(&dir, true, false)?;
    if restore {
        // Simulate a disconnected library before the first setup request.
        let last = serde_json::json!({
            "path": dir.path().join("Disconnected"), "id": "a".repeat(64), "automatic": true
        });
        std::fs::write(
            dir.path().join("App/State/last-vault.json"),
            serde_json::to_vec(&last)?,
        )?;
    }
    browser.open(&child, true)?;
    let path = dir.path().join("New library");
    let steps = checks::first_run(&path, restore)?;
    let steps: Vec<_> = steps.iter().map(String::as_str).collect();
    event_loop(hwnd, browser, child, true, false, Some(&steps))?;
    CONTROL.with(|s| *s.borrow_mut() = None);
    ensure!(
        std::fs::read(path.join("Kit/catalog.json"))? == include_bytes!("../assets/catalog.json")
    );
    ensure!(std::fs::read_dir(path)?.count() == 1);
    Ok(())
}

#[test]
#[ignore = "Isolated WebView2 welcome check"]
fn welcome_create() -> Result<()> {
    first_run(false)
}

#[test]
#[ignore = "Isolated WebView2 restore check"]
fn welcome_restore() -> Result<()> {
    first_run(true)
}

#[cfg(test)]
mod interruption;
#[cfg(test)]
mod privacy;

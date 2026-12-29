use crate::{
    browser::Browser,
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
mod prompt_test;
#[cfg(test)]
mod reader_test;
#[cfg(test)]
mod save_tests;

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
            w!("Offline Vault"),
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
            crate::alerts::TRAY => {
                if matches!(
                    l.0 as u32,
                    WM_LBUTTONUP | windows::Win32::UI::Shell::NIN_BALLOONUSERCLICK
                ) {
                    if IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(hwnd);
                    crate::alerts::clear(hwnd);
                }
            }
            WM_TIMER if w.0 == crate::alerts::EXPIRE => crate::alerts::clear(hwnd),
            WM_DESTROY => {
                crate::alerts::clear(hwnd);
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
            w!("Offline Vault  ·  Offline preview")
        } else {
            w!("Offline Vault")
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
const START_TEST: &str = r#"(()=>{
 if(typeof state==='undefined' || !state?.preview || state.mode!=='offline')return false;
 const menu=document.querySelector('#filter');
 if(!menu||menu.value!=='ready')return false;
 const count=items.filter(x=>ready(x.id)).length;
 if(document.querySelectorAll('#shelf .card').length!==count)return false;
 if(!count&&!document.querySelector('#shelf .empty'))return false;
 menu.value='all';menu.dispatchEvent(new Event('change'));
 if(document.querySelectorAll('#shelf .card').length!==91)return false;
 if(!catalog.desktop || localStorage.length!==0)return false;
 document.querySelector('#nav [data-id="health"]').click();
 return true;
})()"#;
const HEALTH_TEST: &str = r#"(()=>{
 if(!document.querySelector('[data-act="smartDrive"]')||!document.querySelector('[data-act="verifyDrive"]')||!document.querySelector('#driveCheck'))return false;
 const scope=document.querySelector('#catalogScope'),menu=document.querySelector('#filefilter');
 if(!scope||!menu||scope.open||menu.value!=='saved'||!document.querySelector('#savedHealth'))return false;
 if(document.querySelectorAll('#inventory .fileRow').length!==archiveReport.files.filter(f=>f.state!=='missing'||f.previouslyVerified).length)return false;
 menu.value='All';menu.dispatchEvent(new Event('change'));
 if(!scope.open||document.querySelectorAll('#inventory .fileRow').length!==325)return false;
 document.querySelector('#nav [data-id="storage"]').click();
 return true;
})()"#;
const STORAGE_TEST: &str = r#"(()=>{
 const field=document.querySelector('#futureSize');
 if(!field)return false;
 field.value=1; field.dispatchEvent(new Event('input'));
 if(!document.querySelector('#capacityEstimate').textContent.includes('short'))return false;
 field.value=4; field.dispatchEvent(new Event('input'));
 if(!document.querySelector('#capacityEstimate').textContent.includes('2 full copies'))return false;
 document.querySelector('#nav [data-id="ai"]').click();
 if(!document.querySelector('#workspace [data-id="weights"]')||!document.querySelector('#workspace [data-id="media"]'))return false;
 document.querySelector('#workspace [data-id="models"]').click();
 return true;
})()"#;
const MODELS_TEST: &str = r#"(()=>{
 const tab=document.querySelector('[data-act="sourceTab"][data-id="generations"]');
 if(!tab)return false;
 tab.click();
 if(document.querySelectorAll('.genPick').length!==8)return false;
 document.querySelector('#nav [data-id="fav"]').click();
 document.querySelector('[data-act="importPrefs"]').click();
 return !!document.querySelector('#prefsFile') && !state.job.active && !state.launcher;
})()"#;
const READ_BOOK: &str = r#"(()=>{
 if(!state.preview || !ready('devdocs-6'))return false;
 document.querySelector('#modal').close();
 call('research',{id:'devdocs-6',question:'Do tuples require a comma?',deep:true}).then(r=>{
    const match=r.sources.find(x=>x.title==='6. Expressions');
    if(match)read('devdocs-6',match.path);
 });
 return true
})()"#;
const SAVE_BOOK: &str = r#"(()=>{
 const frame=document.querySelector('#frame'),save=document.querySelector('#savearticle');
 if(!frame||!save||save.disabled||!frame.contentDocument?.body?.innerText.includes('comma'))return false;
 save.click();
 persistence.then(()=>location.reload());
 return true
})()"#;
const CHECK_BOOK: &str = r#"(()=>{
 if(!document.querySelector('#shelf .card')||typeof catalog==='undefined'||!catalog?.ui?.articles?.length)return false;
 document.querySelector('#nav [data-id="fav"]').click();
 return !!document.querySelector('[data-act="reopen"]') && !state.job.active && state.mode==='offline'
})()"#;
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
    let steps = [
        START_TEST,
        HEALTH_TEST,
        STORAGE_TEST,
        MODELS_TEST,
        READ_BOOK,
        SAVE_BOOK,
        CHECK_BOOK,
    ];
    let steps = welcome.unwrap_or(if reader { &steps } else { &steps[..4] });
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
                        alert(
                            Some(hwnd),
                            "Vault is still working. Pause the active job or stop the local model before closing. You can minimize this window to keep working in the background.",
                        )
                    }
                    Signal::Closing => {
                        // Keep input disabled until the service has actually exited.
                        let _ = SetWindowTextW(hwnd, w!("Closing Offline Vault…"));
                    }
                    Signal::Running => {}
                }
                if browser.display_lost() && !closing {
                    close_check = None;
                    ensure!(
                        !recovered,
                        "The desktop display stopped twice. Reopen Offline Vault and check Downloads. Unsaved changes may be lost."
                    );
                    recovered = true;
                    browser = restore_display(hwnd, browser, &mut child, test)
                        .context("The display could not reopen. Restart Offline Vault and check Downloads. Unsaved changes may be lost.")?;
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
        if reader {
            println!("Python article opened and bookmark survived reload in temporary settings.")
        }
        println!(
            "Vault desktop passed: 91 cards, 325 inventory rows, capacity estimates, eight generations, import dialog, offline preview and close."
        )
    }
    Ok(())
}
// Leave the pre-0.46.7 browser folders alone, including on rollback.
// WebView2 still needs a writable runtime folder even in private mode.
fn browser_folder(local: &std::path::Path, preview: bool) -> PathBuf {
    local.join("OfflineVault").join(if preview {
        "PrivatePreviewWebView"
    } else {
        "PrivateDesktopWebView"
    })
}

pub fn launch(preview: bool, test: bool, reader: bool) -> Result<()> {
    let class = if test {
        w!("OfflineVault.Check")
    } else if preview {
        w!("OfflineVault.Preview")
    } else {
        w!("OfflineVault.Desktop")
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
    let window = create(w!("OfflineVault.Acceptance"), false)?;
    let hwnd = window.0;
    unsafe { SetWindowTextW(hwnd, w!("Offline Vault - Disposable offline test"))? };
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
            w!("OfflineVault.RestoreTest")
        } else {
            w!("OfflineVault.WelcomeTest")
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
    let action = if restore { "restore" } else { "create" };
    let choose = format!(
        r#"(()=>{{
        if(typeof config==='undefined'||!config?.key||busy)return false;
        document.querySelector('[data-op="{action}"]').click();
        $('path').value={};
        $('review').click();
        return true
    }})()"#,
        serde_json::to_string(&path)?
    );
    let check = if restore {
        r#"!!document.querySelector('#restoreDrive') && !document.querySelector('#tour').open && !state.job.active && state.mode==='offline'"#
    } else {
        r#"(()=>{
        const b=document.querySelector('[data-act="browseCatalog"]');
        if(!b||document.querySelector('#shelf .card')||state.job.active||state.mode!=='offline')return false;
        b.click();
        if(document.querySelectorAll('#shelf .card').length!==91)return false;
        document.querySelector('#workspace [data-act="store-picks"]').click();
        return true
    })()"#
    };
    let mut steps = Vec::new();
    if restore {
        steps.extend([
            r#"(()=>{if(typeof config==='undefined'||!config?.canForget||!config.unavailable||busy)return false;$('forget').click();return true})()"#,
            r#"(()=>{if(busy||$('privacy').hidden||!$('savedPath').textContent.endsWith('Disconnected'))return false;$('cancelForget').click();return true})()"#,
            r#"(()=>{if(busy||document.activeElement!==$('forget'))return false;$('forget').click();return true})()"#,
            r#"(()=>{if(busy||$('privacy').hidden)return false;$('confirmForget').click();return true})()"#,
            r#"(()=>{if(busy||$('forgotten').hidden||!$('recent').hidden||config.last)return false;location.reload();return true})()"#,
            r#"typeof config!=='undefined'&&!!config?.key&&!busy&&$('forgotten').hidden&&!config.last&&!config.canForget&&!config.unavailable"#,
        ]);
    }
    steps.extend([
        choose.as_str(),
        r#"(()=>{if(busy||$('summary').hidden)return false;$('finish').click();return true})()"#,
    ]);
    if restore {
        steps.push(check);
    } else {
        steps.extend([
           r#"(()=>{
              const skip=document.querySelector('#tour[open] .tourActions [data-tour="skip"]');
              if(!skip)return false;
              skip.click();
              return true
           })()"#,
           r#"(()=>{if(catalog.ui.firstTour!=='skipped')return false;location.reload();return true})()"#,
           r#"(()=>{
              if(typeof catalog==='undefined'||catalog?.ui.firstTour!=='skipped'||!document.querySelector('#hero .feature')||document.querySelector('#tour').open)return false;
              document.querySelector('#helpBtn').click();
              document.querySelector('[data-act="replayTour"]').click();
              return true
           })()"#,
           r#"(()=>{
              const tour=document.querySelector('#tour');
              if(!tour?.open||!document.querySelector('#storePlan'))return false;
              for(let i=0;i<8;i++)tour.querySelector('[data-tour="next"]').click();
              return !tour.open&&page==='home'&&!storeView.chosen.size&&!pendingDownload
           })()"#,
           r#"catalog.ui.firstTour==='completed'&&!state.job.active"#,
           r#"(()=>{
              const tap=k=>document.querySelector('[data-community="'+k+'"]').click();
              document.querySelector('#supportBtn').click();
              tap('choose');tap('bug');
              const field=document.querySelector('#communityText');
              field.value='Sample problem\nC:\\Sample\\private.txt';field.oninput();
              tap('preview');
              const preview=document.querySelector('#communityPreview').textContent;
              const save=document.querySelector('[data-community="save"]');
              const approve=document.querySelector('#communityConfirm');
              if(!preview.endsWith('Sample problem\n[hidden]')||!save.disabled||approve.checked)return false;
              // Exercise the real WebView2 dialog without opening a download prompt.
              const create=URL.createObjectURL;
              let attempts=0;
              const unavailable=()=>{attempts++;throw Error('Simulated export failure')};
              try{
                 URL.createObjectURL=unavailable;
                 if(URL.createObjectURL!==unavailable)return false;
                 for(let i=1;i<=2;i++){
                    approve.click();tap('save');
                    if(attempts!==i||approve.checked||!save.disabled||document.activeElement!==approve)return false;
                    if(!document.querySelector('#communityMessage').textContent.includes('could not start'))return false;
                    if(document.querySelector('#communityPreview').textContent!==preview)return false;
                    tap('save');
                    if(attempts!==i)return false
                 }
              }finally{URL.createObjectURL=create}
              tap('close');tap('discard');
              return !document.querySelector('#community').open&&!state.job.active
           })()"#,
           r#"(()=>{
              document.querySelector('#nav [data-id="releases"]').click();
              document.querySelector('[data-act="release-check"]').click();
              document.querySelector('[data-act="release-installed"]').click();
              return true
           })()"#,
           r#"(()=>{
              if(!document.querySelectorAll('.relComponent').length||!document.querySelector('#relNotice').textContent.includes('Nothing was looked up online'))return false;
              if(state.mode!=='offline'||state.job.active||pendingDownload)return false;
              document.querySelector('[data-act="release-signatures"]').click();
              return true
           })()"#,
           r#"(()=>{
              if(document.querySelectorAll('.relSigner').length!==2)return false;
              if(!document.querySelector('#relSignatures').textContent.includes('No signature found'))return false;
              if(state.mode!=='offline'||state.job.active||pendingDownload)return false;
              document.querySelector('#nav [data-id="home"]').click();
              return true
           })()"#,
           check,
           r#"(()=>{
              if(document.querySelectorAll('.pickRow').length!==7||storeView.pc||storeView.chosen.size)return false;
              document.querySelector('.pickRow [data-act="store-collection"][data-id="code"]').click();
              const add=document.querySelector('[data-act="store-add"][data-id="devdocs-6"]');
              if(!add)return false;
              add.click();
              document.querySelector('[data-act="store-review"]').click();
              return true
           })()"#,
           r#"(()=>{
              if(!document.querySelector('.storeReview')||pendingDownload||document.querySelector('[data-act="approveTransfer"]'))return false;
              const file=document.querySelector('.trustFile');
              if(!file?.textContent.includes(by['devdocs-6'].files[0].url)||storeSelection().join()!=='devdocs-6'||state.job.active)return false;
              document.querySelector('#modal').close();
              document.querySelector('#panel [data-act="store-start"]').click();
              document.querySelector('#storeRemember').checked=true;
              document.querySelector('[data-act="store-route"][data-id="store"]').click();
              return true
           })()"#,
           r#"(()=>{if(catalog?.ui.startPage!=='store'||document.querySelector('#modal').open)return false; location.reload();return true})()"#,
           r#"typeof catalog!=='undefined'&&catalog?.ui.startPage==='store'&&catalog.ui.firstTour==='completed'&&!document.querySelector('#tour').open&&page==='store'&&!!document.querySelector('#storePlan')&&!storeView.chosen.size&&!state.job.active"#,
        ]);
    }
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

//! Hidden, generated libraries only. No real browser profiles or modal UI.
use super::closing::{Check, Decision};
use super::privacy::{close, wait_for};
use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

const READY: &str = "typeof catalog!=='undefined' && catalog?.desktop && state?.mode==='offline' && !!document.querySelector('#shelf .card, #shelf .empty')";
const DELAYED: &str = r#"(()=>{
    persistence=new Promise(done=>setTimeout(done,900));
    save('saved',['wiki']);
    save('articles',[{id:'wiki',path:'A/quick',title:'Quick bookmark'}]);
    save('view','list');
    return vaultCloseStatus()==='waiting';
})()"#;

fn open(hwnd: HWND, dir: &tempfile::TempDir, child: &Service) -> Result<Browser> {
    let browser = Browser::create(hwnd, &dir.path().join("WebView"))?;
    browser.open(child, true)?;
    wait_for(&browser, READY)?;
    Ok(browser)
}

#[test]
#[ignore = "Quick window and Library guide close with delayed saves"]
fn desktop_quick_close() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OfflineVault.QuickClose"), false)?;
    for guide in [false, true] {
        let dir = tempfile::Builder::new().prefix("ov-quick-").tempdir()?;
        let child = Service::fixture(&dir, false, !guide)?;
        let browser = open(window.0, &dir, &child)?;
        ensure!(browser.test_screen(DELAYED)? == true);
        if guide {
            ensure!(
                browser.test_screen(
                    r#"(()=>{
                help();document.querySelector('[data-act="quit"]').click();
                return vaultCloseStatus()==='waiting';
            })()"#
                )? == true
            );
        } else {
            // Duplicate close clicks must share the original deadline.
            unsafe {
                PostMessageW(Some(window.0), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                PostMessageW(Some(window.0), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
        }
        event_loop(window.0, browser, child, true, false, Some(&[]))?;
        ensure!(unsafe { IsWindowEnabled(window.0) }.as_bool());
        let service = Service::reopen_fixture(dir.path(), !guide)?;
        let reopened = open(window.0, &dir, &service)?;
        ensure!(reopened.test_screen("favorites.has('wiki') && savedList()[0]?.title==='Quick bookmark' && view==='list' && vaultCloseStatus()==='ready'")?==true);
        close(reopened)?;
        println!("Guide={guide} delayed favorite, bookmark and view survived immediate close.");
    }
    Ok(())
}

// Exercise the same polling code as the timer, substituting the user's
// response so that a test can never leave a modal window waiting.
fn decide(hwnd: HWND, browser: &Browser, yes: bool, reason: &str) -> Result<Decision> {
    let mut check = Check::start(hwnd, browser);
    ensure!(!unsafe { IsWindowEnabled(hwnd) }.as_bool());
    let start = Instant::now();
    loop {
        browser.test_screen("true")?; // pump WebView callbacks on the STA
        let result = check.advance(browser, |_, message| {
            ensure!(message.contains(reason), "Unexpected warning: {message}");
            Ok(yes)
        })?;
        if result != Decision::Wait {
            return Ok(result);
        }
        ensure!(start.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[test]
#[ignore = "Rejected and stalled saves with scripted warning responses"]
fn desktop_save_warning() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OfflineVault.SaveWarning"), false)?;
    let hwnd = window.0;
    let dir = tempfile::Builder::new()
        .prefix("ov-save-warning-")
        .tempdir()?;
    let child = Service::fixture(&dir, false, false)?;
    let browser = open(hwnd, &dir, &child)?;
    // Use a rejected payload in the fixture instead of touching drive permissions.
    browser.test_screen("save('startPage','invalid');save('light',true);true")?;
    wait_for(&browser, "vaultCloseStatus()==='failed'")?;
    ensure!(decide(hwnd, &browser, false, "could not save")? == Decision::Stay);
    ensure!(unsafe { IsWindowEnabled(hwnd) }.as_bool());
    ensure!(decide(hwnd, &browser, true, "could not save")? == Decision::Close);
    browser.test_screen("save('startPage','home');true")?;
    wait_for(&browser, "vaultCloseStatus()==='ready'")?;
    browser.test_screen(
        "persistence=new Promise(r=>window.releaseSave=r);save('view','compact');true",
    )?;
    let start = Instant::now();
    ensure!(decide(hwnd, &browser, false, "still waiting")? == Decision::Stay);
    ensure!(start.elapsed() >= Duration::from_secs(5));
    ensure!(unsafe { IsWindowEnabled(hwnd) }.as_bool());
    browser.test_screen("window.releaseSave();true")?;
    wait_for(&browser, "vaultCloseStatus()==='ready'")?;
    ensure!(decide(hwnd, &browser, false, "unexpected")? == Decision::Close);
    close(browser)?;
    drop(child);
    let service = Service::reopen_fixture(dir.path(), false)?;
    let reopened = open(hwnd, &dir, &service)?;
    ensure!(
        reopened.test_screen(
            "catalog.ui.startPage==='home' && view==='compact' && catalog.ui.light===true"
        )? == true
    );
    close(reopened)?;
    Ok(())
}

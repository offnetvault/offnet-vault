//! Same-origin storage probe. Only generated settings in disposable folders.
use super::*;
use windows::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

pub(super) fn wait_for(browser: &Browser, script: &str) -> Result<()> {
    let start = Instant::now();
    while browser.test_screen(script)? != true {
        ensure!(
            start.elapsed() < Duration::from_secs(12),
            "Timed out waiting for {script}"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

pub(super) fn close(browser: Browser) -> Result<()> {
    let mut pid = 0;
    // Wait for this fixture's browser process to exit. Dropping the wrapper
    // alone would only test a new tab and could conceal a persistence bug.
    unsafe {
        browser.web.BrowserProcessId(&mut pid)?;
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid)?;
        drop(browser);
        let result = WaitForSingleObject(process, 12000);
        CloseHandle(process)?;
        ensure!(result == WAIT_OBJECT_0, "Fixture browser still running");
    }
    Ok(())
}

#[test]
#[ignore = "Isolated WebView2 storage and restart check"]
fn desktop_retention() -> Result<()> {
    let dir = tempfile::Builder::new().prefix("ov-retention-").tempdir()?;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OfflineVault.RetentionTest"), false)?;
    let regular = browser_folder(dir.path(), false);
    let preview = browser_folder(dir.path(), true);
    ensure!(regular != preview);
    for old in ["DesktopWebView", "PreviewWebView"] {
        ensure!(regular != dir.path().join("OfflineVault").join(old));
        ensure!(preview != dir.path().join("OfflineVault").join(old));
    }
    let mut previous_key = String::new();
    for (profile, is_preview) in [(regular, false), (preview, true)] {
        let library = tempfile::Builder::new().prefix("ov-sample-").tempdir()?;
        let child = Service::fixture(&library, false, is_preview)?;
        ensure!(child.window_key.len() == 64 && previous_key != child.window_key);
        previous_key.clone_from(&child.window_key);
        let open = |profile: &std::path::Path| -> Result<Browser> {
            let browser = Browser::create(window.0, profile)?;
            browser.open(&child, true)?;
            wait_for(
                &browser,
                "typeof catalog!=='undefined' && catalog?.desktop && !catalog.independent && state?.mode==='offline' && by?.wiki && !!document.querySelector('#shelf .card, #shelf .empty')",
            )?;
            ensure!(browser.test_screen("state.preview")? == is_preview);
            let visible = browser.test_screen(
                "[location.href,document.cookie,localStorage,sessionStorage,catalog.key]",
            )?;
            ensure!(
                !visible.to_string().contains(&child.window_key),
                "Private key in page data"
            );
            Ok(browser)
        };
        let browser = open(&profile)?;
        let storage = "[localStorage.getItem('ov-sample'),document.cookie.includes('ovsample=temporary'),localStorage.getItem('saved')]";
        ensure!(browser.test_screen(storage)? == serde_json::json!([null, false, null]));
        ensure!(
            browser.test_screen(
                r#"(()=>{
                localStorage.setItem('ov-sample','temporary');
                document.cookie='ovsample=temporary; Max-Age=1800; SameSite=Strict; Path=/';
                save('saved',['wiki']);
                save('articles',[{id:'wiki',path:'A/sample',title:'Sample shelf'}]);
                save('view','list');
                persistence.then(()=>window.fixtureSaved=true);
                return true;
            })()"#
            )? == true
        );
        wait_for(&browser, "window.fixtureSaved===true")?;
        ensure!(browser.test_screen(storage)? == serde_json::json!(["temporary", true, null]));
        ensure!(
            browser.test_screen("localStorage.length===1 && load('saved',[])[0]==='wiki'")? == true
        );
        // Verify that the live page can use the fixture data before closing.
        ensure!(browser.test_screen("savedList()[0]?.title==='Sample shelf'")? == true);
        // Load the exact same origin in the other runtime folder while the
        // first is still open. A port change must not mask storage leakage.
        let other = open(&browser_folder(dir.path(), !is_preview))?;
        ensure!(other.test_screen(storage)? == serde_json::json!([null, false, null]));
        close(other)?;
        ensure!(browser.test_screen(storage)? == serde_json::json!(["temporary", true, null]));
        close(browser)?;
        let browser = open(&profile)?;
        ensure!(browser.test_screen(storage)? == serde_json::json!([null, false, null]));
        ensure!(browser.test_screen("localStorage.length===0")? == true);
        ensure!(browser.test_screen("favorites.has('wiki') && view==='list' && savedList()[0]?.title==='Sample shelf' && catalog.ui.saved[0]==='wiki'")? == true);
        close(browser)?;
        println!(
            "Preview={is_preview} same-origin restart dropped test cookie and site storage, kept Vault settings."
        );
    }
    Ok(())
}

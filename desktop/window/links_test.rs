//! What leaves the window after a click, from the real page in a hidden WebView.
//! The test records it. No browser and no email app opens.
use super::{
    privacy::{close, wait_for},
    *,
};

#[test]
#[ignore = "Report and donation links from a hidden WebView"]
fn desktop_links() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OffNetVault.LinksTest"), false)?;
    let dir = tempfile::Builder::new().prefix("ov-links-").tempdir()?;
    let child = Service::fixture(&dir, false, false)?;
    let browser = Browser::create(window.0, &dir.path().join("WebView"))?;
    browser.open(&child, true)?;
    wait_for(
        &browser,
        "typeof catalog!=='undefined' && catalog?.desktop && state?.mode==='offline' && !!document.querySelector('#shelf .card, #shelf .empty')",
    )?;
    browser.test_screen("if($('#tour')?.open)$('#tour').close();true")?;

    // Nothing opens by itself. The page remembers a click for five seconds, and
    // for WebView2 every script of this test so far was one.
    std::thread::sleep(Duration::from_secs(6));
    browser.play("window.open('https://example.org/')", false)?;
    ensure!(browser.take_left().is_empty());

    browser.play(checks::REPORT, true)?;
    let sent = browser.take_left();
    ensure!(sent == [checks::REPORT_DRAFT], "Unexpected draft {sent:?}");
    ensure!(browser.test_screen(checks::REPORT_SENT)? == true);

    // Offline only shows the address. Online opens it after a click.
    browser.play("$('#community').querySelector('[data-community=close]').click();$('[data-community=discard]').click();$('#supportBtn').click()", true)?;
    ensure!(
        browser.test_screen(
            "!$('[data-community=openPage]')&&$('#community').innerText.includes(supportPage)"
        )? == true
    );
    ensure!(browser.take_left().is_empty());
    browser.play("$('[data-community=close]').click();state.mode='online';$('#supportBtn').click();$('[data-community=openPage]').click();state.mode='offline'", true)?;
    ensure!(browser.take_left() == ["https://ko-fi.com/offnetvault"]);

    // Even a click opens only what the rules allow.
    for other in [
        "mailto:someone@example.org?subject=x&body=x",
        "mailto:support@offnetvault.com?subject=x&body=x&attach=x",
        "file:///C:/Windows/notepad.exe",
        "ms-settings:about",
        "http://example.org/",
    ] {
        browser.play(&format!("window.open('{other}')"), true)?;
    }
    let left = browser.take_left();
    ensure!(left.is_empty(), "Unexpected links {left:?}");
    println!("Report draft and donation page need a click. Nothing else left the window.");
    close(browser)
}

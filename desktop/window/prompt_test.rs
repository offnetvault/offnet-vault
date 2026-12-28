//! Exercise browser edition HTTP authentication in an isolated WebView.
//! No desktop key, ordinary browser profile, saved passwords or real library.
use super::{
    privacy::{close, wait_for},
    *,
};
use std::{
    cell::Cell,
    fs,
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    rc::Rc,
};
use webview2_com::{
    BasicAuthenticationRequestedEventHandler, Microsoft::Web::WebView2::Win32::ICoreWebView2_10,
    take_pwstr,
};
use windows::core::{Interface, PWSTR};

struct Fixture(Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[test]
#[ignore = "Browser edition challenge on a hidden disposable WebView"]
fn browser_approval() -> Result<()> {
    let temp = tempfile::Builder::new()
        .prefix("ov-browser-flow-")
        .tempdir()?;
    let root = temp.path().join("sample");
    fs::create_dir_all(root.join("Kit"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../../assets/catalog.json"),
    )?;
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let mut child = Fixture(
        Command::new(project.join("target/release/offline-vault.exe"))
            .creation_flags(0x08000000)
            .current_dir(temp.path())
            .arg("--root")
            .arg(&root)
            .arg("--state")
            .arg(temp.path().join("profile"))
            .args(["--port", "0"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut lines = BufReader::new(child.0.stdout.take().context("Missing test output")?).lines();
    let intro = lines.next().context("Missing test address")??;
    let port = intro
        .strip_prefix("Offline Vault - browser edition - http://127.0.0.1:")
        .context("Unexpected test address")?
        .parse::<u16>()?;
    ensure!(port > 0);
    let address = format!("http://127.0.0.1:{port}/");
    let password = lines
        .take(6)
        .map_while(Result::ok)
        .find_map(|s| s.strip_prefix("Browser password: ").map(HSTRING::from))
        .context("Missing temporary password")?;
    ensure!(password.len() == 16);
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OfflineVault.BrowserApprovalTest"), false)?;
    let browser = Browser::create(window.0, &temp.path().join("WebView"))?;
    let count = Rc::new(Cell::new(0u32));
    let observed = count.clone();
    let expected = address.clone();
    unsafe {
        let mut token = 0;
        browser
            .web
            .cast::<ICoreWebView2_10>()?
            .add_BasicAuthenticationRequested(
                &BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        args.SetCancel(true)?;
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        let uri = take_pwstr(uri);
                        if uri == expected && observed.get() == 0 {
                            observed.set(1);
                            let result = args.Response()?;
                            result.SetUserName(w!("vault"))?;
                            result.SetPassword(&password)?;
                            args.SetCancel(false)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        browser.web.Navigate(&HSTRING::from(address))?;
    }
    let ready = "typeof catalog!=='undefined' && !!catalog && !catalog.desktop && !!document.querySelector('#sessionStrip') && state.mode==='offline' && !!document.querySelector('#shelf .card, #shelf .empty')";
    wait_for(&browser, ready)?;
    ensure!(count.get() == 1);
    super::reader_test::exercise(&browser)?;
    browser.test_screen(
        "save('saved',['wiki']);persistence.then(()=>window.savedFixture=true);true",
    )?;
    wait_for(
        &browser,
        "window.savedFixture===true && vaultCloseStatus()==='ready'",
    )?;
    unsafe {
        browser.web.Reload()?;
    }
    wait_for(
        &browser,
        &format!("({ready}) && !window.savedFixture && favorites.has('wiki')"),
    )?;
    browser.test_screen("if(document.querySelector('#tour').open)document.querySelector('#tour').close();document.querySelector('#sessionStrip button').click();document.querySelector('#sessionConfirm').click();true")?;
    wait_for(
        &browser,
        "browserSession.ended && !!document.querySelector('#sessionEnd')",
    )?;
    close(browser)?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.0.try_wait()? {
            ensure!(status.success());
            break;
        }
        ensure!(start.elapsed() < Duration::from_secs(12));
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("Browser challenge, library, favorite, reload and confirmed stop passed.");
    Ok(())
}

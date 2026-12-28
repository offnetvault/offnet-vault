//! Use the live service's reader policy and a generated article in both
//! kinds of hidden WebView. No real books or public destinations are needed.
use super::{
    privacy::{close, wait_for},
    *,
};
use std::{cell::Cell, rc::Rc};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::{Win32::UI::Shell::SHCreateMemStream, core::PWSTR};

const ARTICLE: &str = r##"<!doctype html><title>Field guide</title>
<link rel="stylesheet" href="../I/page.css">
<img id="picture" src="../I/picture.svg">
<img id="other" src="/book/wiki/I/private.svg">
<iframe src="nested"></iframe>
<script>document.title='Unexpected script'</script>
<a id="next" href="Next%20chapter#note" target="_blank" ping="ping" download>Next</a>
<a id="section" href="#note">Section</a><p id="note">Note</p>
<a id="outside" href="/api/status">Controls</a>
<area id="map" href="/book/wiki/A/sample">
<svg><a id="svg" href="/book/wiki/A/sample"><text>Other</text></a></svg>
<a id="bad" href="%ff">Invalid</a>"##;

pub(super) fn exercise(browser: &Browser) -> Result<()> {
    // The child uses a disposable catalog with no books. Even the missing
    // article gets the production CSP, including this exact local port.
    browser.test_screen("fetch('/book/books/A/missing').then(r=>window.samplePolicy=r.headers.get('Content-Security-Policy'));true")?;
    wait_for(browser, "!!window.samplePolicy")?;
    let policy = browser.test_screen("window.samplePolicy")?;
    let policy = policy.as_str().context("Missing policy")?.to_owned();
    let origin = browser.test_screen("location.origin")?;
    let origin = origin.as_str().context("Missing origin")?.to_owned();
    ensure!(policy.contains(&format!("img-src {origin}/book/books/ data:")));
    let env = browser.fixture_environment();
    let unexpected = Rc::new(Cell::new(false));
    let seen = unexpected.clone();
    unsafe {
        let mut token = 0;
        browser
            .web
            .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        browser.web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move|_,args|{
            if let Some(a)=args {
                let mut uri=PWSTR::null();
                a.Request()?.Uri(&mut uri)?;
                let uri=take_pwstr(uri);
                let Some(path)=uri.strip_prefix(&origin) else{return Ok(())};
                let (mime,body)=match path.split('#').next().unwrap_or("") {
                    "/book/books/A/First"=> ("text/html",ARTICLE),
                    "/book/books/A/Next%20chapter"=>("text/html","<!doctype html><title>Next chapter</title><p id='note'>Sample</p>"),
                    "/book/books/I/page.css"=>("text/css","body{color:rgb(11,22,33)}"),
                    "/book/books/I/picture.svg"=>("image/svg+xml",r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="8"><rect width="16" height="8"/></svg>"#),
                    p if p.starts_with("/book/")=>{seen.set(true);("text/plain","Unexpected reader request")},
                    _=>return Ok(())
                };
                let bytes=SHCreateMemStream(Some(body.as_bytes()));
                let headers=HSTRING::from(format!("Content-Type: {mime}\r\nContent-Security-Policy: {policy}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff"));
                a.SetResponse(&env.CreateWebResourceResponse(bytes.as_ref(),200,w!("OK"),&headers)?)?;
            }
            Ok(())
        })),&mut token)?;
    }
    browser.test_screen("if($('#tour')?.open)$('#tour').close();study.found=[{id:'books',path:'A/First'}];studyAction('viewSource','0');true")?;
    wait_for(
        browser,
        r#"$('#frame')?.contentDocument?.title==='Field guide' && !$('#savearticle').disabled"#,
    )?;
    ensure!(
        browser.test_screen(
            r#"(()=>{
        const doc=$('#frame').contentDocument,el=id=>doc.getElementById(id);
        const next=el('next');
        return el('picture').naturalWidth===16 && !el('other').naturalWidth &&
            doc.defaultView.getComputedStyle(doc.body).color==='rgb(11, 22, 33)' &&
            ['outside','map','svg','bad'].every(id=>!el(id).hasAttribute('href')) &&
            el('section').hash==='#note' && next.hash==='#note' &&
            ['target','download','ping'].every(k=>!next.hasAttribute(k))
    })()"#
        )? == true,
        "Unexpected article link, image or style"
    );
    browser.test_screen("openEntry('../../api/status');$('#savearticle').click();$('#frame').contentDocument.getElementById('next').click();true")?;
    wait_for(
        browser,
        "$('#frame')?.contentDocument?.title==='Next chapter' && !$('#savearticle').disabled && savedList()[0]?.path==='A/First'",
    )?;
    browser.test_screen(r#"$('#reader [data-act="back"]').click();true"#)?;
    wait_for(
        browser,
        "$('#frame')?.contentDocument?.title==='Field guide' && $('#savearticle').classList.contains('saved')",
    )?;
    browser.test_screen("$('#reader').close();true")?;
    wait_for(browser, "!reading && vaultCloseStatus()==='ready'")?;
    ensure!(
        !unexpected.get(),
        "Unexpected nested document, cross-book image or article"
    );
    println!("Generated citation, CSS, image, isolated links, bookmark and Back passed.");
    Ok(())
}

#[test]
#[ignore = "Generated desktop reader in a hidden WebView"]
fn desktop_reader() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OfflineVault.ReaderTest"), false)?;
    let dir = tempfile::Builder::new()
        .prefix("ov-reader-window-")
        .tempdir()?;
    let child = Service::fixture(&dir, false, false)?;
    let browser = Browser::create(window.0, &dir.path().join("WebView"))?;
    browser.open(&child, true)?;
    wait_for(
        &browser,
        "typeof catalog!=='undefined' && catalog?.desktop && state?.mode==='offline' && !!document.querySelector('#shelf .card, #shelf .empty')",
    )?;
    exercise(&browser)?;
    close(browser)
}

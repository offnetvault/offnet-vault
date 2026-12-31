//! The real window with the real service and a temporary folder. Each test needs
//! a screen and a process of its own, so `tests/linux_windows.py` starts them.
use super::*;

const READY: &str = "typeof catalog!=='undefined' && catalog?.desktop && state?.mode==='offline' && !!document.querySelector('#shelf .card, #shelf .empty')";

thread_local! {
    // What a click would have opened outside. A test opens nothing.
    pub static LEFT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn folder() -> Result<tempfile::TempDir> {
    Ok(tempfile::Builder::new().prefix("ov-linux-").tempdir()?)
}
fn play(dir: &tempfile::TempDir, first: bool, steps: &[&str]) -> Result<()> {
    let steps = steps.iter().map(|s| s.to_string()).collect();
    show(false, Some(steps), || {
        if first {
            Service::fixture(dir, false, false)
        } else {
            Service::reopen_fixture(dir.path(), false)
        }
    })
}

#[test]
#[ignore = "Needs a screen"]
fn create_first_library() -> Result<()> {
    let dir = folder()?;
    let path = dir.path().join("New library");
    let steps = checks::first_run(&path, false)?;
    show(false, Some(steps), || Service::fixture(&dir, true, false))?;
    ensure!(
        std::fs::read(path.join("Kit/catalog.json"))?
            == include_bytes!("../../assets/catalog.json")
    );
    ensure!(std::fs::read_dir(path)?.count() == 1);
    Ok(())
}

#[test]
#[ignore = "Needs a screen"]
fn restore_after_a_lost_library() -> Result<()> {
    let dir = folder()?;
    let path = dir.path().join("New library");
    let steps = checks::first_run(&path, true)?;
    show(false, Some(steps), || {
        let service = Service::fixture(&dir, true, false)?;
        // The library of last time is on a drive that is not connected.
        let last = serde_json::json!({
            "path": dir.path().join("Disconnected"), "id": "a".repeat(64), "automatic": true
        });
        std::fs::write(
            dir.path().join("App/State/last-vault.json"),
            serde_json::to_vec(&last)?,
        )?;
        Ok(service)
    })
}

#[test]
#[ignore = "Needs a screen"]
fn keeps_settings_but_no_browsing_data() -> Result<()> {
    let dir = folder()?;
    play(
        &dir,
        true,
        &[
            READY,
            r#"(()=>{
                localStorage.setItem('ov-sample','temporary');
                document.cookie='ovsample=temporary; Max-Age=1800; SameSite=Strict; Path=/';
                save('saved',['wiki']);
                save('articles',[{id:'wiki',path:'A/sample',title:'Sample shelf'}]);
                save('view','list');
                return localStorage.getItem('ov-sample')==='temporary' && document.cookie.includes('ovsample=temporary');
            })()"#,
            // Closing right away still waits for the three changes above.
            "true",
        ],
    )?;
    play(
        &dir,
        false,
        &[
            READY,
            "localStorage.length===0 && !document.cookie && favorites.has('wiki') && view==='list' && savedList()[0]?.title==='Sample shelf' && catalog.ui.saved[0]==='wiki'",
        ],
    )
}

#[test]
#[ignore = "Needs a screen"]
fn slow_saves_finish_before_closing() -> Result<()> {
    let dir = folder()?;
    play(
        &dir,
        true,
        &[
            READY,
            r#"(()=>{
                persistence=new Promise(done=>setTimeout(done,900));
                save('saved',['wiki']);
                save('view','list');
                return vaultCloseStatus()==='waiting';
            })()"#,
        ],
    )?;
    play(
        &dir,
        false,
        &[READY, "favorites.has('wiki') && view==='list'"],
    )
}

#[test]
#[ignore = "Needs a screen"]
fn warns_about_lost_changes() -> Result<()> {
    for (script, reason) in [
        (
            "(()=>{save('startPage','invalid');save('light',true);return true})()",
            checks::SAVE_FAILED,
        ),
        (
            "(()=>{persistence=new Promise(()=>{});save('view','compact');return true})()",
            checks::SAVE_SLOW,
        ),
        (
            "(()=>{vaultCloseStatus=()=>{throw Error('broken')};return true})()",
            checks::SAVE_UNKNOWN,
        ),
    ] {
        // A test cannot answer the question, so it stops with its reason.
        let problem = play(&folder()?, true, &[READY, script])
            .unwrap_err()
            .to_string();
        ensure!(problem.contains(reason), "Unexpected: {problem}");
    }
    Ok(())
}

#[test]
fn screens_that_the_sandbox_can_reach() {
    for (display, file) in [
        (":0", Some("/tmp/.X11-unix/X0")),
        (":95.0", Some("/tmp/.X11-unix/X95")),
        ("localhost:10.0", None),
        (":", None),
        (":1/../2", None),
        ("", None),
    ] {
        assert_eq!(screen_file(display).as_deref(), file.map(Path::new));
    }
}

#[test]
#[ignore = "Needs a screen"]
fn pages_speak_of_this_system() -> Result<()> {
    // Programs for Windows in the catalog may say so. The app itself may not.
    let walk = r#"(()=>{
        if(!window.walk){
            window.walk={found:[]};
            const wait=ms=>new Promise(done=>setTimeout(done,ms));
            const look=where=>{
                const text=document.body.innerText.replaceAll('llama.cpp for Windows','').replaceAll('Windows on Arm','');
                for(const part of text.match(/.{0,50}(?:Windows|\.exe\b|\.cmd\b|\bDLL|WebView2|Defender|\b[A-Z]:\\).{0,30}/g)||[])walk.found.push(where+': '+part);
            };
            (async()=>{
                for(const name of ['home','store','ai','models','localAI','study','machines','storage','backup','restore','recovery','readiness','health','dashboard','down','updates','releases','github','fav']){
                    navigate(name);
                    await wait(450);
                    look(name);
                }
                for(const act of ['network','privacyGuide','componentReport','inbox','speedDialog']){
                    navigate('health');
                    const b=document.createElement('button');
                    b.dataset.act=act;
                    document.querySelector('#panel').append(b);
                    b.click();
                    await wait(350);
                    if(!document.querySelector('#modal').open)walk.found.push(act+' did not open');
                    document.querySelectorAll('#modal details').forEach(d=>d.open=true);
                    look(act);
                    document.querySelector('#modal').close();
                }
                walk.done=true;
            })().catch(e=>{walk.found.push(String(e));walk.done=true});
        }
        return !walk.done?false:walk.found.length?walk.found.join('\n'):true
    })()"#;
    play(&folder()?, true, &[READY, walk])
}

// `tests/book_pages.py` prepares a library and says what to do in it.
#[test]
#[ignore = "Needs a screen and a prepared folder"]
fn follow_prepared_steps() -> Result<()> {
    let root = std::env::var_os("OFFNET_VAULT_STEPS").context("No prepared folder")?;
    let dir = tempfile::Builder::new()
        .prefix("ov-steps-")
        .tempdir_in(root)?;
    let mut steps: Vec<String> =
        serde_json::from_slice(&std::fs::read(dir.path().join("../steps.json"))?)?;
    steps.insert(0, READY.into());
    for name in ["Kit", "Library"] {
        std::fs::rename(dir.path().join("..").join(name), dir.path().join(name))?;
    }
    show(false, Some(steps), || Service::fixture(&dir, false, false))
}

#[test]
#[ignore = "Needs a screen"]
fn page_stays_inside_vault() -> Result<()> {
    // Each try leaves the page as it is. No request goes out.
    play(
        &folder()?,
        true,
        &[
            READY,
            r#"(()=>{
                window.stillHere=true;
                location.href='https://example.org/';
                return true
            })()"#,
            "window.stillHere===true && location.pathname==='/'",
            r#"(()=>{
                const frame=document.createElement('iframe');
                frame.id='outside';
                frame.src='https://example.org/';
                document.body.append(frame);
                fetch('https://example.org/').then(()=>window.reached=true,()=>window.refused=true);
                window.opened=window.open('https://example.org/');
                return true
            })()"#,
            "window.stillHere===true && window.refused===true && !window.reached && !window.opened",
            // The key that opens this window is nowhere in the page.
            "fetch('/api/catalog').then(r=>window.own=r.status),true",
            "window.own===200 && !/[0-9a-f]{64}/.test(document.cookie+JSON.stringify(localStorage)+location.href)",
        ],
    )
}

#[test]
#[ignore = "Needs a screen"]
fn words_are_not_highlighted() -> Result<()> {
    // WebKit ignores the name of this rule that other browsers use. With the
    // wrong one, dragging over a page or Ctrl+A turns all of it blue.
    play(
        &folder()?,
        true,
        &[
            READY,
            r#"(()=>{
                const found=(place,wanted)=>{
                    const all=[...document.querySelectorAll(place)];
                    return all.length>0 && all.every(e=>getComputedStyle(e).webkitUserSelect===wanted)
                };
                document.querySelector('#reportBtn').click();
                const page=found('body,#nav .nav,#hero *,#workspace button,#shelf *,#community h2,#community button,#community p','none');
                return page && found('#query,#community .canCopy','text')
            })()"#,
        ],
    )
}

#[test]
#[ignore = "Needs a screen"]
fn opens_a_report_and_the_donation_page() -> Result<()> {
    // The page has to use links for this. WebKit does not ask about window.open.
    play(
        &folder()?,
        true,
        &[
            READY,
            checks::REPORT,
            checks::REPORT_SENT,
            r#"(()=>{
                const tap=k=>document.querySelector('[data-community="'+k+'"]').click();
                tap('close');tap('discard');
                state.mode='online';
                document.querySelector('#supportBtn').click();
                tap('openPage');
                state.mode='offline';
                for(const url of ['mailto:someone@example.org?subject=x&body=x','file:///etc/hostname','http://example.org/']){
                    const link=document.createElement('a');
                    link.href=url;link.target='_blank';link.click()
                }
                return true
            })()"#,
            "!document.querySelector('#community').open",
        ],
    )?;
    let left = LEFT.take();
    ensure!(
        left == [checks::REPORT_DRAFT, "https://ko-fi.com/offnetvault"],
        "Unexpected links {left:?}"
    );
    Ok(())
}

//! What the window asks its page, with the texts for closing. The same on
//! every system. The self-test uses only temporary folders and settings.

/// Setup has no library preference queue. Its writes are guarded separately
/// by the service session lock. Never expose a web message or host object.
pub const CLOSE_STATUS: &str =
    "typeof vaultCloseStatus === 'function' ? vaultCloseStatus() : 'ready'";
pub const SAVE_FAILED: &str = "Vault could not save all your changes.";
pub const SAVE_SLOW: &str = "Vault is still waiting for your changes to be saved.";
pub const SAVE_UNKNOWN: &str = "Vault could not check whether your changes were saved.";
pub const BUSY: &str = "Vault is still working. Pause the active job or stop the local model before closing. You can minimize this window to keep working in the background.";
pub const DISPLAY_TWICE: &str = "The desktop display stopped twice. Reopen OffNet Vault and check Downloads. Unsaved changes may be lost.";

/// Writes a report, approves it and chooses Send by email. For the window tests.
#[cfg(test)]
pub const REPORT: &str = r#"(()=>{
 const tap=k=>document.querySelector('[data-community="'+k+'"]').click();
 document.querySelector('#reportBtn').click();
 tap('bug');
 const field=document.querySelector('#communityText');
 field.value="It's 50% done (twice) & stops.\nSecond line";field.oninput();
 tap('preview');tap('mail');
 document.querySelector('#communityConfirm').click();
 tap('mail');
 return true
})()"#;
#[cfg(test)]
pub const REPORT_DRAFT: &str = "mailto:support@offnetvault.com?subject=OffNet%20Vault%20%C2%B7%20Report%20a%20problem&body=OffNet%20Vault%20%C2%B7%20Report%20a%20problem%0D%0A%0D%0AIt%27s%2050%25%20done%20%28twice%29%20%26%20stops.%0D%0ASecond%20line";
#[cfg(test)]
pub const REPORT_SENT: &str = "document.querySelector('#communityMessage').textContent.startsWith('Your email app should open')";

pub fn close_question(reason: &str) -> String {
    format!(
        "{reason}\n\nClose anyway? Unsaved bookmarks or settings may be lost.\n\nChoose No to return to Vault."
    )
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
 const topics=document.querySelector('#savedTopics');
 if(!topics||!shelfData.loaded)return false;
 const saved=[...items.filter(x=>ready(x.id)),...shelfData.cards];
 if(topics.querySelectorAll('.groupRow').length!==savedTopicRows(saved).length)return false;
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

pub fn steps(reader: bool) -> &'static [&'static str] {
    const ALL: &[&str] = &[
        START_TEST,
        HEALTH_TEST,
        STORAGE_TEST,
        MODELS_TEST,
        READ_BOOK,
        SAVE_BOOK,
        CHECK_BOOK,
    ];
    if reader { ALL } else { &ALL[..4] }
}

pub fn passed(reader: bool) {
    if reader {
        println!("Python article opened and bookmark survived reload in temporary settings.")
    }
    println!(
        "Vault desktop passed: 91 cards, 325 inventory rows, saved topics, eight generations, import dialog, offline preview and close."
    )
}

/// Everything someone does on the very first start, step by step.
#[cfg(test)]
pub fn first_run(path: &std::path::Path, restore: bool) -> anyhow::Result<Vec<String>> {
    let action = if restore { "restore" } else { "create" };
    let choose = format!(
        r#"(()=>{{
        if(typeof config==='undefined'||!config?.key||busy)return false;
        document.querySelector('[data-op="{action}"]').click();
        $('path').value={};
        $('review').click();
        return true
    }})()"#,
        serde_json::to_string(path)?
    );
    let check = if restore {
        r#"!!document.querySelector('#restoreDrive') && !document.querySelector('#tour').open && !state.job.active && state.mode==='offline'"#
    } else {
        r#"(()=>{
        const b=document.querySelector('[data-act="browseCatalog"]');
        if(!b||document.querySelector('#shelf .card')||state.job.active||state.mode!=='offline')return false;
        b.click();
        if(document.querySelectorAll('#shelf .card').length!==91)return false;
        document.querySelector('#toolbar [data-act="store-picks"]').click();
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
              document.querySelector('#reportBtn').click();
              tap('bug');
              const field=document.querySelector('#communityText');
              field.value='Sample problem\nC:\\Sample\\private.txt';field.oninput();
              tap('preview');
              const preview=document.querySelector('#communityPreview').textContent;
              const save=document.querySelector('[data-community="save"]');
              const approve=document.querySelector('#communityConfirm');
              if(!preview.endsWith('Sample problem\n[hidden]')||!save.disabled||approve.checked)return false;
              // Exercise the real dialog without opening a download prompt.
              const create=URL.createObjectURL;
              let attempts=0;
              const unavailable=()=>{attempts++;throw Error('Simulated export failure')};
              try{
                 URL.createObjectURL=unavailable;
                 if(URL.createObjectURL!==unavailable)return false;
                 tap('save');
                 if(attempts)return false;
                 approve.click();
                 for(let i=1;i<=2;i++){
                    tap('save');
                    if(attempts!==i||save.disabled)return false;
                    if(!document.querySelector('#communityMessage').textContent.includes('could not be saved'))return false;
                    if(document.querySelector('#communityPreview').textContent!==preview)return false
                 }
              }finally{URL.createObjectURL=create}
              tap('close');tap('discard');
              return !document.querySelector('#community').open&&!state.job.active
           })()"#,
           r#"(()=>{
              document.querySelector('#nav [data-id="storage"]').click();
              document.querySelector('#workspace [data-id="releases"]').click();
              document.querySelector('[data-act="release-check"]').click();
              document.querySelector('[data-act="release-installed"]').click();
              return true
           })()"#,
           r#"(()=>{
              if(!document.querySelectorAll('.relComponent').length||!document.querySelector('#relNotice').textContent.includes('Nothing was looked up online'))return false;
              if(state.mode!=='offline'||state.job.active||pendingDownload)return false;
              // Only Windows can check who signed a program.
              if(!onLinux)document.querySelector('[data-act="release-signatures"]').click();
              return true
           })()"#,
           r#"(()=>{
              if(document.querySelectorAll('.relSigner').length!==(onLinux?0:2)||!!document.querySelector('.relWin')===onLinux)return false;
              if(!onLinux&&!document.querySelector('#relSignatures').textContent.includes('No signature found'))return false;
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
    Ok(steps.into_iter().map(str::to_owned).collect())
}

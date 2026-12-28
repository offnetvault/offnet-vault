//! Only the isolated test child exits without running destructors. No process
//! enumeration, forced termination or access to the user's browser folders.
use super::privacy::{close, wait_for};
use super::*;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    thread,
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        WaitForSingleObject,
    },
};

const CHILD: &str = "VAULT_DISPOSABLE_EXIT_TEST";
const READY: &str = "typeof catalog!=='undefined' && catalog?.desktop && state?.mode==='offline' && !state.job.active && !!document.querySelector('#shelf .card, #shelf .empty')";
const SAVED: &str = "favorites.has('wiki') && savedList()[0]?.title==='Sample shelf' && view==='list' && !state.job.active";
const STORAGE: &str =
    "[localStorage.getItem('ov-interrupt'),document.cookie.includes('ovexit=fictional')]";

fn seeded(hwnd: HWND, dir: &Path, service: &Service, preview: bool) -> Result<Browser> {
    let browser = Browser::create(hwnd, &browser_folder(dir, preview))?;
    browser.open(service, true)?;
    wait_for(&browser, READY)?;
    ensure!(browser.test_screen("state.preview")? == preview);
    ensure!(
        browser.test_screen(
            r#"(()=>{
        window.unsavedTestDraft=true;
        localStorage.setItem('ov-interrupt','fictional');
        document.cookie='ovexit=fictional; Max-Age=1800; SameSite=Strict; Path=/';
        save('saved',['wiki']);
        save('articles',[{id:'wiki',path:'A/sample',title:'Sample shelf'}]);
        save('view','list');
        persistence.then(()=>window.fixtureSaved=true);
        return true;
    })()"#
        )? == true
    );
    wait_for(&browser, "window.fixtureSaved===true")?;
    ensure!(browser.test_screen(STORAGE)? == serde_json::json!(["fictional", true]));
    Ok(browser)
}

#[test]
#[ignore = "Isolated display recovery with simulated WebView2 exit notification"]
fn desktop_display_recovery() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OfflineVault.DisplayTest"), false)?;
    let dir = tempfile::Builder::new()
        .prefix("ov-display-test-")
        .tempdir()?;
    let child = Service::fixture(&dir, false, false)?;
    let browser = seeded(window.0, dir.path(), &child, false)?;
    let session = browser.test_screen("catalog.key")?;
    ensure!(session.is_string());
    let check =
        format!("({READY}) && !window.unsavedTestDraft && catalog.key==={session} && ({SAVED})");
    browser.simulate_display_exit();
    event_loop(window.0, browser, child, true, false, Some(&[&check]))?;
    let mut title = [0u16; 128];
    let len = unsafe { GetWindowTextW(window.0, &mut title) } as usize;
    ensure!(String::from_utf16_lossy(&title[..len]).contains("Display restored"));
    Ok(())
}

struct Process(HANDLE);
impl Process {
    fn watch(pid: u32) -> Result<Self> {
        ensure!(pid != 0);
        // Observation only. These handles cannot stop processes.
        Ok(Self(unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )?
        }))
    }
    fn exit_code(&self) -> Result<u32> {
        let mut code = 0;
        unsafe {
            ensure!(
                WaitForSingleObject(self.0, 15000) == WAIT_OBJECT_0,
                "Fixture process still running"
            );
            GetExitCodeProcess(self.0, &mut code)?;
        }
        Ok(code)
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn interrupted_child(hwnd: HWND, preview: bool) -> Result<()> {
    let dir = std::env::current_dir()?;
    ensure!(
        dir.parent() == Some(std::env::temp_dir().as_path())
            && dir
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ov-exit-test-")
    );
    ensure!(fs::read(dir.join("Kit/catalog.json"))? == include_bytes!("../../assets/catalog.json"));
    let service = Service::reopen_fixture(&dir, preview)?;
    let browser = seeded(hwnd, &dir, &service, preview)?;
    let mut pid = 0;
    unsafe {
        browser.web.BrowserProcessId(&mut pid)?;
    }
    let port: u16 = service
        .origin
        .strip_prefix("http://127.0.0.1:")
        .context("Origin")?
        .parse()?;
    fs::write(
        dir.join("ready.tmp"),
        serde_json::to_vec(&(service.pid(), pid, port))?,
    )?;
    fs::rename(dir.join("ready.tmp"), dir.join("ready.json"))?;
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    ensure!(input.trim() == "exit");
    // Skip both Service::drop and Browser::drop. Windows closes the pipes.
    std::process::exit(73)
}

fn runtime_files(folder: &Path) -> Result<usize> {
    use std::os::windows::fs::MetadataExt;
    let mut count = 0;
    for file in fs::read_dir(folder)? {
        let file = file?;
        let meta = fs::symlink_metadata(file.path())?;
        if meta.file_attributes() & 0x400 != 0 {
            continue;
        }
        if meta.is_dir() {
            count += runtime_files(&file.path())?;
        } else if meta.is_file() {
            count += 1;
        }
    }
    Ok(count)
}

#[test]
#[ignore = "Abrupt exit of a disposable Windows desktop host"]
fn desktop_interrupted() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _apartment = Apartment;
    let window = create(w!("OfflineVault.ExitTest"), false)?;
    if let Ok(mode) = std::env::var(CHILD) {
        return interrupted_child(window.0, mode.parse()?);
    }
    for preview in [false, true] {
        let dir = tempfile::Builder::new().prefix("ov-exit-test-").tempdir()?;
        drop(Service::fixture(&dir, false, preview)?);
        let root = dir.path();
        let mut host = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "window::interruption::desktop_interrupted",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, preview.to_string())
            .current_dir(root)
            .stdin(Stdio::piped())
            .spawn()?;
        let ready = root.join("ready.json");
        let start = Instant::now();
        while !ready.exists() {
            ensure!(
                host.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(30),
                "Test host did not start"
            );
            thread::sleep(Duration::from_millis(35));
        }
        let (engine, web, port): (u32, u32, u16) = serde_json::from_slice(&fs::read(ready)?)?;
        let service = Process::watch(engine)?;
        let view = Process::watch(web)?;
        let conflict = Service::reopen_fixture(root, preview)
            .err()
            .context("Profile should still be locked")?;
        ensure!(
            conflict.to_string().contains("already open"),
            "Unexpected startup failure"
        );
        writeln!(host.stdin.take().unwrap(), "exit")?;
        ensure!(host.wait()?.code() == Some(73));
        ensure!(
            service.exit_code()? == 0,
            "Service did not drain on pipe loss"
        );
        let _ = view.exit_code()?;
        let profile = browser_folder(root, preview);
        println!(
            "Preview={preview} WebView2 runtime files after host loss: {}",
            runtime_files(&profile)?
        );
        let probe = Browser::create(window.0, &profile)?;
        probe.storage_probe(port)?;
        wait_for(&probe, "document.title==='Offline test probe'")?;
        ensure!(probe.test_screen("location.origin")? == format!("http://127.0.0.1:{port}"));
        ensure!(probe.test_screen(STORAGE)? == serde_json::json!([null, false]));
        close(probe)?;
        let service = Service::reopen_fixture(root, preview)?;
        let reopened = Browser::create(window.0, &profile)?;
        reopened.open(&service, true)?;
        wait_for(&reopened, READY)?;
        ensure!(
            reopened.test_screen(SAVED)? == true
                && reopened.test_screen("state.preview")? == preview
        );
        close(reopened)?;
        drop(service);
        println!(
            "Preview={preview} pipe exit, lock release, original origin and saved settings passed."
        );
    }
    Ok(())
}

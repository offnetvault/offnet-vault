//! Per-user Windows setup. No arbitrary destination, silent install,
// registry edits, network requests or replacement of data. Settings are
// copied from an older version only when the person asks for it. The installed
// program starts only when the person presses the button that opens it.
#![windows_subsystem = "windows"]

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Write,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
    process::{Command, Stdio},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistFile,
        },
        UI::{
            Shell::{
                FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT,
                SHGetKnownFolderPath, ShellLink,
            },
            WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, w},
};

#[path = "setup/dialog.rs"]
mod dialog;
mod prerequisites;
#[path = "setup/readiness.rs"]
mod readiness;
#[path = "setup/removal.rs"]
mod removal;
#[path = "setup/settings.rs"]
mod settings;

const NAME: &str = concat!("Offline Vault ", env!("CARGO_PKG_VERSION"));
const LAUNCHER: &str = "Offline Vault.exe";
// Generated from the checksum-verified kit. Every entry is a fixed
// relative name, embedded file contents and an independently recorded SHA-256.
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../local/setup-",
    env!("CARGO_PKG_VERSION"),
    ".rs"
));

#[link(name = "kernel32")]
unsafe extern "system" {
    fn MoveFileW(existing: PCWSTR, destination: PCWSTR) -> i32;
    fn GetDriveTypeW(root: PCWSTR) -> u32;
}

fn folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: Windows provides an allocated, terminated path for the current user.
    unsafe {
        let value = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = value.to_string();
        CoTaskMemFree(Some(value.0.cast()));
        Ok(PathBuf::from(path?))
    }
}

fn checked_parent(dir: &Path) -> Result<()> {
    let Some(Component::Prefix(prefix)) = dir.components().next() else {
        bail!("A local Windows folder is required.")
    };
    ensure!(
        matches!(prefix.kind(), Prefix::Disk(_)) && dir.is_absolute(),
        "Use a local Windows folder."
    );
    let root = HSTRING::from(dir.ancestors().last().unwrap().as_os_str());
    // SAFETY: root is a terminated, borrowed drive root string.
    ensure!(
        unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == 3,
        "Setup needs local fixed storage."
    );
    for ancestor in dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let info = fs::symlink_metadata(ancestor)?;
        ensure!(
            info.is_dir() && info.file_attributes() & 0x400 == 0,
            "A folder is redirected. Use the portable ZIP in a local folder."
        );
    }
    Ok(())
}

fn require_free(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => bail!(
            "Already present:\n{}\n\nSetup will not replace anything. Keep your existing copy and follow START HERE.txt for updates.",
            path.display()
        ),
    }
}

fn publish(source: &Path, target: &Path) -> Result<()> {
    // No replace flag, even if another process creates the destination after review.
    let from = HSTRING::from(source.as_os_str());
    let to = HSTRING::from(target.as_os_str());
    // SAFETY: both paths are terminated and remain alive across the call.
    if unsafe { MoveFileW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr())) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

fn verify(dir: &Path) -> Result<()> {
    for &(name, _, expected) in FILES {
        let mut sha = Sha256::new();
        std::io::copy(&mut File::open(dir.join(name))?, &mut sha)?;
        ensure!(
            format!("{:X}", sha.finalize()) == expected,
            "The copy of {name} failed verification."
        );
    }
    Ok(())
}

fn make_shortcut(target: &Path, file: &Path) -> Result<()> {
    // SAFETY: COM is initialized on this thread. The staged shortcut is new.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.join(LAUNCHER).as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(target.as_os_str()))?;
        link.SetDescription(&HSTRING::from(NAME))?;
        let persist: IPersistFile = link.cast()?;
        persist.Save(&HSTRING::from(file.as_os_str()), true)?;
    }
    ensure!(file.metadata()?.len() > 0, "Empty shortcut");
    Ok(())
}

struct Plan {
    target: PathBuf,
    shortcut: PathBuf,
}
impl Plan {
    fn paths(base: &Path, menu: &Path) -> Result<Self> {
        checked_parent(base)?;
        checked_parent(menu)?;
        let plan = Self {
            target: base.join(NAME),
            shortcut: menu.join(format!("{NAME}.lnk")),
        };
        Ok(plan)
    }

    fn new(base: &Path, menu: &Path) -> Result<Self> {
        let plan = Self::paths(base, menu)?;
        require_free(&plan.target)?;
        require_free(&plan.shortcut)?;
        Ok(plan)
    }

    fn install(&self, settings: Option<&settings::Settings>) -> Result<bool> {
        let base = self.target.parent().context("Missing local folder")?;
        let menu = self.shortcut.parent().context("Missing Start menu")?;
        ensure!(
            self.target == base.join(NAME) && self.shortcut == menu.join(format!("{NAME}.lnk"))
        );
        checked_parent(base)?;
        checked_parent(menu)?;
        require_free(&self.target)?;
        require_free(&self.shortcut)?;
        let staging = tempfile::Builder::new()
            .prefix("vault-copy-")
            .tempdir_in(base)?;
        fs::create_dir(staging.path().join("App"))?;
        ensure!(FILES.len() >= 17);
        for &(name, data, _) in FILES {
            ensure!(
                Path::new(name)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
            );
            let mut file = File::create_new(staging.path().join(name))?;
            file.write_all(data)?;
            file.sync_all()?;
        }
        verify(staging.path())?;
        if let Some(settings) = settings {
            settings.copy(staging.path())?;
        }
        let links = tempfile::Builder::new()
            .prefix("vault-link-")
            .tempdir_in(menu)?;
        let link = links.path().join("program.lnk");
        make_shortcut(&self.target, &link)?;
        removal::enroll(self, staging.path(), &link)?;
        require_free(&self.shortcut)?;
        publish(staging.path(), &self.target)?;
        let _ = staging.keep();
        // Do not remove the program or an unrelated shortcut if a new link
        // appeared during installation. Report the actual outcome instead.
        Ok(publish(&link, &self.shortcut).is_ok())
    }
}

// Others may still read this file, but nobody can change, move or delete it.
fn pinned(path: &Path) -> Result<File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(path)
        .with_context(|| format!("Could not open {}", path.display()))?;
    let info = file.metadata()?;
    ensure!(
        info.is_file() && info.file_attributes() & 0x400 == 0,
        "Unexpected link at {}.",
        path.display()
    );
    Ok(file)
}

// Check the installed launcher again and keep it unchanged while Windows
// starts it. It checks its own service and reader files the same way.
fn launcher(plan: &Plan) -> Result<(Command, Vec<File>)> {
    let folder = removal::pin_dir(&plan.target)?;
    let path = plan.target.join(LAUNCHER);
    let mut file = pinned(&path)?;
    let mut sha = Sha256::new();
    std::io::copy(&mut file, &mut sha)?;
    let expected = FILES.iter().find(|(name, _, _)| *name == LAUNCHER);
    ensure!(
        expected.is_some_and(|(_, _, hash)| format!("{:X}", sha.finalize()) == *hash),
        "{LAUNCHER} has changed since it was installed, so Setup did not open it."
    );
    let mut command = Command::new(path);
    command
        .current_dir(&plan.target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok((command, vec![folder, file]))
}

fn open(plan: &Plan) -> Result<()> {
    let (mut command, _unchanged) = launcher(plan)?;
    command.spawn().context("Windows could not open it.")?;
    Ok(())
}

fn finish(plan: &Plan, done: &dialog::Page) -> Result<()> {
    if dialog::show(done)? == dialog::Choice::Open {
        open(plan)?;
    }
    Ok(())
}

fn self_test() -> Result<()> {
    let tmp = tempfile::Builder::new().prefix("vault-setup-").tempdir()?;
    let base = tmp.path().join("Sample folder");
    let menu = tmp.path().join("Sample menu");
    fs::create_dir(&base)?;
    fs::create_dir(&menu)?;
    let plan = Plan::new(&base, &menu)?;
    ensure!(!plan.target.exists() && !plan.shortcut.exists());
    fs::write(&plan.shortcut, b"keep")?;
    ensure!(plan.install(None).is_err() && !plan.target.exists());
    ensure!(fs::read(&plan.shortcut)? == b"keep");
    fs::rename(&plan.shortcut, menu.join("keep.txt"))?;
    readiness::self_test(&plan)?;
    verify(&plan.target)?;
    ensure!(plan.shortcut.metadata()?.len() > 0);
    // Prepare the start without starting anything. Only the exact launcher
    // qualifies and it cannot be swapped before Windows opens it.
    let exe = plan.target.join(LAUNCHER);
    let (command, unchanged) = launcher(&plan)?;
    ensure!(
        command.get_program() == exe.as_os_str()
            && command.get_args().len() == 0
            && command.get_current_dir() == Some(plan.target.as_path())
            && fs::write(&exe, b"swapped").is_err()
            && fs::rename(&exe, plan.target.join("moved.exe")).is_err()
    );
    drop(unchanged);
    let program = fs::read(&exe)?;
    fs::write(&exe, b"changed")?;
    ensure!(launcher(&plan).is_err());
    fs::write(&exe, program)?;
    ensure!(launcher(&plan).is_ok());
    let state = plan.target.join("App/State");
    fs::create_dir(&state)?;
    fs::write(state.join("keep.txt"), b"sample")?;
    ensure!(plan.install(None).is_err());
    ensure!(fs::read(state.join("keep.txt"))? == b"sample");
    let other = tmp.path().join("other");
    fs::create_dir(&other)?;
    ensure!(Plan::new(&base, &other).is_err());
    let src = other.join("next");
    let dst = other.join("existing");
    fs::write(&src, b"next")?;
    fs::write(&dst, b"unchanged")?;
    ensure!(publish(&src, &dst).is_err() && fs::read(&dst)? == b"unchanged");
    verify(&plan.target)?;
    settings::self_test(tmp.path())?;
    removal::self_test(&plan)?;
    println!(
        "Offline Vault Setup self-test passed. All {} files, shortcut and existing data checked.",
        FILES.len()
    );
    Ok(())
}

fn run(test: bool) -> Result<()> {
    // SAFETY: initialize and release this main thread's COM apartment exactly once.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    let _apartment = Apartment;
    if test {
        return self_test();
    }
    if dialog::waiting() {
        return Ok(());
    }
    let base = folder(&FOLDERID_LocalAppData)?;
    let menu = folder(&FOLDERID_Programs)?;
    let plan = Plan::paths(&base, &menu)?;
    if removal::present(&plan.target)? {
        return removal::run(&plan);
    }
    ensure!(
        !removal::present(&plan.shortcut)?,
        "An older Start menu shortcut has the same name:\n{}\n\nSetup never replaces files. Delete that shortcut, then open Setup again.",
        plan.shortcut.display()
    );
    match readiness::install(&plan, dialog::show) {
        Ok(Some(done)) => finish(&plan, &done),
        Ok(None) => Ok(()),
        // Another Setup window finished first.
        Err(_) if removal::present(&plan.target)? => removal::run(&plan),
        Err(e) => Err(e),
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let test = args.len() == 1 && args[0] == "--self-test";
    if !args.is_empty() && !test {
        return std::process::ExitCode::FAILURE;
    }
    if let Err(e) = run(test) {
        if test {
            eprintln!("{e:#}")
        } else {
            let page = dialog::Page {
                look: dialog::Look::Error,
                title: "Setup stopped".into(),
                text: format!("{e:#}\n\nYour library and settings were not changed."),
                details: String::new(),
                note: "",
                buttons: Vec::new(),
                start: dialog::Choice::Stop,
                asks: false,
            };
            // The older message box also works if Windows can't show the page.
            if dialog::show(&page).is_err() {
                let text = HSTRING::from(format!("{}\n\n{}", page.title, page.text));
                unsafe {
                    MessageBoxW(None, &text, &HSTRING::from(NAME), MB_OK | MB_ICONERROR);
                }
            }
        }
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

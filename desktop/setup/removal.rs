//! Reversible, per-version maintenance. Only the original fixed filenames
//! and shortcut can move. Profiles and unrelated files are never enumerated.
use super::{
    dialog::{self, Choice, Look, Page},
    *,
};
use std::{
    mem::{offset_of, size_of},
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_RENAME_INFO, FileRenameInfo, GetFileInformationByHandle,
        SetFileInformationByHandle,
    },
};

const HOLD: &str = "Setup backup";
const RECORD: &str = "Installation.dat";
const OPEN_LINK: u32 = 0x00200000;
const REPARSE: u32 = 0x400;

// Bind the exact shortcut bytes to this installation without resolving a
// shell link or storing any file paths in the installation record.
fn link_stamp(plan: &Plan, file: &mut File) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    for path in [&plan.target, &plan.shortcut] {
        for ch in path.as_os_str().encode_wide().chain([0]) {
            hash.update(ch.to_le_bytes());
        }
    }
    ensure!(
        (1..=1024 * 1024).contains(&file.metadata()?.len()),
        "Unexpected shortcut size."
    );
    std::io::copy(file, &mut hash)?;
    Ok(hash.finalize().into())
}

pub(super) fn enroll(plan: &Plan, staged: &Path, shortcut: &Path) -> Result<()> {
    let folder = staged.join(HOLD);
    fs::create_dir(&folder)?;
    let stamp = link_stamp(plan, &mut File::open(shortcut)?)?;
    let mut file = File::create_new(folder.join(RECORD))?;
    file.write_all(&stamp)?;
    file.sync_all()?;
    Ok(())
}

pub(super) fn present(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
        Ok(_) => Ok(true),
    }
}

pub(super) fn pin_dir(path: &Path) -> Result<File> {
    checked_parent(path)?;
    let dir = fs::OpenOptions::new()
        .read(true)
        .share_mode(3) // no delete sharing
        .custom_flags(OPEN_LINK | 0x02000000) // FILE_FLAG_BACKUP_SEMANTICS
        .open(path)?;
    let meta = dir.metadata()?;
    ensure!(
        meta.is_dir() && meta.file_attributes() & REPARSE == 0,
        "Unexpected folder link."
    );
    Ok(dir)
}

fn pin_file(path: &Path, moving: bool) -> Result<File> {
    // For moves also request write access so a running mapped executable
    // cannot pass the preflight. No file contents are changed.
    let mut opts = fs::OpenOptions::new();
    opts.read(true).share_mode(0).custom_flags(OPEN_LINK);
    if moving {
        opts.access_mode(0x80000000 | 0x40000000 | 0x00010000); // read, write, DELETE
    }
    let file = opts.open(path).with_context(|| {
        format!(
            "Close all Vault sessions and other programs using {}.",
            path.display()
        )
    })?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is borrowed from the file and the output is writable.
    unsafe {
        GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info)?;
    }
    ensure!(
        file.metadata()?.is_file()
            && info.dwFileAttributes & REPARSE == 0
            && info.nNumberOfLinks == 1,
        "Unexpected link or file at {}.",
        path.display()
    );
    Ok(file)
}

// Rename the exact handle verified in the preview. A destination that
// appeared after confirmation must never be replaced, including on rollback.
fn relocate(file: &File, destination: &Path) -> Result<()> {
    let name: Vec<u16> = destination.as_os_str().encode_wide().collect();
    ensure!(destination.is_absolute() && name.len() < 32767);
    let bytes = name.len() * 2;
    let total = size_of::<FILE_RENAME_INFO>() + bytes;
    let mut storage = vec![0usize; total.div_ceil(size_of::<usize>())];
    let ptr = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: word-aligned storage holds the Windows header and the UTF-16
    // tail. ReplaceIfExists, RootDirectory and the terminator stay zero.
    unsafe {
        (*ptr).FileNameLength = bytes as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr().cast::<u8>(),
            ptr.cast::<u8>().add(offset_of!(FILE_RENAME_INFO, FileName)),
            bytes,
        );
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileRenameInfo,
            ptr.cast(),
            total as u32,
        )?;
    }
    Ok(())
}

fn held(plan: &Plan, name: &str) -> PathBuf {
    plan.target
        .join(HOLD)
        .join(format!("{}.saved", name.replace('/', "_")))
}

// Only a look at which files exist. It also works while Vault is open.
// Every move still needs the full review below.
fn installed(plan: &Plan) -> Result<bool> {
    let shortcut = format!("{NAME}.lnk");
    for name in FILES.iter().map(|f| f.0).chain([shortcut.as_str()]) {
        if present(&held(plan, name))? {
            return Ok(false);
        }
    }
    present(&plan.target.join(LAUNCHER))
}

// Windows error 32 or 33. Another program has one of the files open.
pub(super) fn in_use(error: &anyhow::Error) -> bool {
    error
        .chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|cause| matches!(cause.raw_os_error(), Some(32 | 33)))
}

struct Entry {
    name: String,
    live: PathBuf,
    held: PathBuf,
    file: File,
    stored: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Remove,
    Restore,
    Recover,
}

struct Review {
    entries: Vec<Entry>,
    _guards: Vec<File>,
    action: Action,
}

impl Review {
    fn open(plan: &Plan) -> Result<Self> {
        use std::io::Read;
        let app = plan.target.join("App");
        let backup = plan.target.join(HOLD);
        let menu = plan.shortcut.parent().context("Missing Programs folder")?;
        ensure!(
            plan.target.components().next() == menu.components().next(),
            "Setup requires the program and shortcut on the same local drive for reversible removal."
        );
        let mut guards = Vec::new();
        for dir in [&plan.target, &app, &backup, menu] {
            guards.push(pin_dir(dir).with_context(|| {
                format!("Check the original installation folder {}.", dir.display())
            })?);
        }
        for profile in ["State", "PreviewState"] {
            let dir = app.join(profile);
            if present(&dir)? {
                guards.push(pin_dir(&dir)?);
                let lock = dir.join("instance.lock");
                if present(&lock)? {
                    guards.push(pin_file(&lock, false)?);
                }
            }
        }
        let mut record = pin_file(&backup.join(RECORD), false).context(
            "This installation needs its original Setup backup and installation record.",
        )?;
        let mut stamp = [0u8; 32];
        ensure!(
            record.metadata()?.len() == 32,
            "Unexpected installation record."
        );
        record.read_exact(&mut stamp)?;
        guards.push(record);
        let mut entries = Vec::new();
        // The shortcut and launcher go away first and return last.
        let mut names = FILES.to_vec();
        names.sort_by_key(|(name, _, _)| *name != LAUNCHER);
        let shortcut = plan
            .shortcut
            .file_name()
            .context("Missing shortcut name")?
            .to_str()
            .context("Invalid shortcut name")?;
        for (name, expected) in std::iter::once((shortcut, None)).chain(
            names
                .into_iter()
                .map(|(name, data, hash)| (name, Some((data.len(), hash)))),
        ) {
            let live = if expected.is_some() {
                plan.target.join(name)
            } else {
                plan.shortcut.clone()
            };
            let held = held(plan, name);
            let stored = present(&held)?;
            ensure!(
                present(&live)? != stored,
                "Missing or duplicate copy of {name}. Keep both folders intact and check your backup."
            );
            let mut file = pin_file(if stored { &held } else { &live }, true)?;
            if let Some((size, digest)) = expected {
                ensure!(
                    file.metadata()?.len() == size as u64,
                    "The size of {name} has changed."
                );
                let mut sha = Sha256::new();
                std::io::copy(&mut file, &mut sha)?;
                ensure!(
                    format!("{:X}", sha.finalize()) == digest,
                    "The installed file {name} has changed."
                );
            } else {
                ensure!(
                    link_stamp(plan, &mut file)? == stamp,
                    "The shortcut or installation record has changed."
                );
            }
            entries.push(Entry {
                name: name.to_owned(),
                live,
                held,
                file,
                stored,
            });
        }
        ensure!(entries.len() == FILES.len() + 1);
        let count = entries.iter().filter(|e| e.stored).count();
        let action = if count == 0 {
            Action::Remove
        } else if count == entries.len() {
            Action::Restore
        } else {
            Action::Recover
        };
        if action != Action::Remove {
            entries.retain(|e| e.stored);
            entries.reverse();
        }
        Ok(Self {
            entries,
            _guards: guards,
            action,
        })
    }

    fn page(&self, plan: &Plan) -> Page {
        let (verb, end, text, button) = match self.action {
            Action::Remove => (
                "Remove",
                "?",
                "Your library, downloads and settings stay on this PC.\n\nSetup keeps the program files in a backup folder, so this does not free up space. To put the program back later, open this Setup file again.",
                "&Remove",
            ),
            Action::Restore => (
                "Install",
                " again?",
                "You removed it earlier. Setup kept the program files and can put them back. Your library, downloads and settings are still here.",
                "&Install",
            ),
            Action::Recover => (
                "Repair",
                "?",
                "Setup was stopped last time before it finished. Some program files are still in its backup folder and it can put them back now.\n\nYour library, downloads and settings are not affected.",
                "&Repair",
            ),
        };
        let list = self
            .entries
            .iter()
            .filter(|e| e.live != plan.shortcut)
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let shortcut = if self.entries.iter().any(|e| e.live == plan.shortcut) {
            plan.shortcut.display().to_string()
        } else {
            "Already in place".to_owned()
        };
        let details = format!(
            "Program folder\n{}\n\nFiles\n{}\n\nStart menu shortcut\n{shortcut}\n\nBackup folder\n{}\n\nUnsigned build. Setup moves only these files and never replaces others.",
            plan.target.display(),
            if list.is_empty() {
                "Already in place"
            } else {
                &list
            },
            plan.target.join(HOLD).display()
        );
        Page {
            look: if self.action == Action::Recover {
                Look::Warning
            } else {
                Look::Vault
            },
            title: format!("{verb} {NAME}{end}"),
            text: text.into(),
            details,
            note: "",
            buttons: vec![(Choice::Go, button.into())],
            // Enter never removes the program.
            start: if self.action == Action::Remove {
                Choice::Stop
            } else {
                Choice::Go
            },
            asks: true,
        }
    }

    fn apply(&self) -> Result<()> {
        for (i, entry) in self.entries.iter().enumerate() {
            if let Err(error) = relocate(&entry.file, entry.destination()) {
                let mut returned = true;
                for earlier in self.entries[..i].iter().rev() {
                    if relocate(&earlier.file, earlier.original()).is_err() {
                        returned = false;
                    }
                }
                let result = if returned {
                    "Earlier moves were undone."
                } else {
                    "Keep both folders. Run the same Setup again to review recovery."
                };
                bail!("Could not move {}. {result}\n{error}", entry.name);
            }
        }
        Ok(())
    }
}

impl Entry {
    fn destination(&self) -> &Path {
        if self.stored { &self.live } else { &self.held }
    }
    fn original(&self) -> &Path {
        if self.stored { &self.held } else { &self.live }
    }
}

fn review(plan: &Plan, approve: impl FnOnce(&Page) -> Result<bool>) -> Result<Option<Action>> {
    let session = Review::open(plan)?;
    if !approve(&session.page(plan))? {
        return Ok(None);
    }
    session.apply()?;
    Ok(Some(session.action))
}

// Setup opened again while the program is in place. Most people only want
// to open it, so that comes first and removing always asks once more.
fn already(plan: &Plan) -> Result<Page> {
    let text = if present(&plan.shortcut)? {
        "You can open it from the Start menu any time. You do not need this Setup file for that."
    } else {
        "Its Start menu shortcut is missing. You can open it here."
    };
    Ok(Page {
        look: Look::Vault,
        title: format!("{NAME} is already installed"),
        text: text.into(),
        details: format!("Program folder\n{}", plan.target.display()),
        note: "",
        buttons: vec![
            (Choice::Open, "&Open Offline Vault".into()),
            (
                Choice::Remove,
                "&Remove it from this PC\nYour library, downloads and settings stay. Setup asks once more first.".into(),
            ),
        ],
        start: Choice::Open,
        asks: true,
    })
}

pub(super) fn close_first(name: &str, work: &str, error: &anyhow::Error) -> Page {
    Page {
        look: Look::Warning,
        title: format!("Close {name} first"),
        text: format!(
            "Setup can’t {work} while they are in use. Close the Offline Vault window, and its command window if you use it in your browser. Then choose Try again."
        ),
        details: format!("{error:#}"),
        note: "",
        buttons: vec![(Choice::Go, "&Try again".into())],
        start: Choice::Go,
        asks: true,
    }
}

fn moved(plan: &Plan, action: Action) -> Page {
    let removed = action == Action::Remove;
    Page {
        look: Look::Vault,
        title: if removed {
            format!("{NAME} was removed")
        } else {
            format!("{NAME} is installed again")
        },
        text: if removed {
            "Your library, downloads and settings are still on this PC.\n\nTo put the program back, open this Setup file again."
        } else {
            "Open it from the Start menu. Your library, downloads and settings are as you left them."
        }
        .into(),
        details: if removed {
            format!(
                "Keep this folder. Setup needs it to put the program back.\n{}",
                plan.target.join(HOLD).display()
            )
        } else {
            format!("Program folder\n{}", plan.target.display())
        },
        note: "",
        buttons: if removed {
            Vec::new()
        } else {
            vec![(Choice::Open, "&Open now".into())]
        },
        start: if removed { Choice::Stop } else { Choice::Open },
        asks: false,
    }
}

pub(super) fn run(plan: &Plan) -> Result<()> {
    if installed(plan)? {
        match dialog::show(&already(plan)?)? {
            Choice::Open => return open(plan),
            Choice::Remove => {}
            _ => return Ok(()),
        }
    }
    let action = loop {
        match review(plan, |page| Ok(dialog::show(page)? == Choice::Go)) {
            Err(e) if in_use(&e) => {
                let page = close_first(NAME, "move the program files", &e);
                if dialog::show(&page)? != Choice::Go {
                    return Ok(());
                }
            }
            result => {
                break result.with_context(|| {
                    format!(
                        "Something in the program folder is not as Setup left it, so nothing more was changed. Keep this folder as it is, with its Setup backup:\n{}\n\nReason",
                        plan.target.display()
                    )
                })?;
            }
        }
    };
    match action {
        Some(action) => finish(plan, &moved(plan, action)),
        None => Ok(()),
    }
}

// Invoked only with the new installation created by --self-test. Simulated
// interruption drops the verified handles without running a recovery step.
pub(super) fn self_test(plan: &Plan) -> Result<()> {
    let app = plan.target.join("App");
    let backup = plan.target.join(HOLD);
    let state = app.join("State");
    let preview = app.join("PreviewState");
    fs::create_dir(&preview)?;
    fs::write(preview.join("vault.sqlite"), b"preview")?;
    fs::write(state.join("vault.sqlite"), b"regular")?;
    let extra = plan.target.join("personal.part");
    fs::write(&extra, b"user data")?;
    let untouched = || -> Result<()> {
        ensure!(
            fs::read(&extra)? == b"user data"
                && fs::read(preview.join("vault.sqlite"))? == b"preview"
                && fs::read(state.join("vault.sqlite"))? == b"regular"
                && fs::read(state.join("keep.txt"))? == b"sample"
        );
        Ok(())
    };
    let link = fs::read(&plan.shortcut)?;
    // Opened again, Setup offers to open the program. It never goes
    // straight to removing it, and Enter never means remove.
    ensure!(installed(plan)?);
    let again = already(plan)?;
    again.check(&[Choice::Open, Choice::Remove], Choice::Open)?;
    ensure!(again.asks && again.title.contains("already installed"));
    ensure!(again.text.contains("Start menu any time"));
    let mut shown = String::new();
    ensure!(
        review(plan, |page| {
            page.check(&[Choice::Go], Choice::Stop)?;
            ensure!(page.asks && page.title.starts_with("Remove "));
            ensure!(page.text.contains("library, downloads and settings stay"));
            shown = page.details.clone();
            Ok(false)
        })?
        .is_none()
    );
    ensure!(shown.contains(&plan.shortcut.display().to_string()));
    for &(name, _, _) in FILES {
        ensure!(shown.contains(name));
    }
    ensure!(review(plan, |_| bail!("No window")).is_err());
    verify(&plan.target)?;
    ensure!(fs::read(&plan.shortcut)? == link);
    let busy = |plan: &Plan| -> Result<()> {
        ensure!(installed(plan)?);
        let error = Review::open(plan).err().context("Moved a file in use")?;
        ensure!(in_use(&error));
        close_first(NAME, "move the program files", &error).check(&[Choice::Go], Choice::Go)
    };
    for profile in [&state, &preview] {
        let locked = File::create_new(profile.join("instance.lock"))?;
        busy(plan)?;
        drop(locked);
    }
    let held_open = File::open(app.join("OfflineVault.exe"))?;
    busy(plan)?;
    drop(held_open);
    // Even an exact program with another hard link must not move.
    {
        let links = tempfile::tempdir_in(&backup)?;
        fs::hard_link(
            plan.target.join("START HERE.txt"),
            links.path().join("other.txt"),
        )?;
        ensure!(Review::open(plan).is_err());
    }
    let original = fs::read(plan.target.join("START HERE.txt"))?;
    let mut changed = original.clone();
    changed[0] ^= 1;
    fs::write(plan.target.join("START HERE.txt"), &changed)?;
    ensure!(
        Review::open(plan).is_err_and(|e| !in_use(&e))
            && fs::read(plan.target.join("START HERE.txt"))? == changed
    );
    fs::write(plan.target.join("START HERE.txt"), &original)?;
    fs::write(&plan.shortcut, b"different shortcut")?;
    ensure!(Review::open(plan).is_err() && fs::read(&plan.shortcut)? == b"different shortcut");
    fs::write(&plan.shortcut, &link)?;
    let saved = backup.join("Installation.dat.test");
    publish(&backup.join(RECORD), &saved)?;
    ensure!(Review::open(plan).is_err());
    publish(&saved, &backup.join(RECORD))?;
    // A new destination after approval tests both no-overwrite and rollback.
    {
        let check = Review::open(plan)?;
        let conflict = check.entries[4].held.clone();
        fs::write(&conflict, b"keep this")?;
        ensure!(check.apply().is_err());
        drop(check);
        verify(&plan.target)?;
        ensure!(fs::read(&plan.shortcut)? == link && fs::read(&conflict)? == b"keep this");
        ensure!(Review::open(plan).is_err());
        publish(&conflict, &backup.join("unrelated.txt"))?;
    }
    for count in 1..=FILES.len() {
        let check = Review::open(plan)?;
        ensure!(check.action == Action::Remove);
        for e in &check.entries[..count] {
            relocate(&e.file, e.destination())?;
        }
        drop(check);
        let partial = Review::open(plan)?;
        ensure!(partial.action == Action::Recover && partial.entries.len() == count);
        let page = partial.page(plan);
        page.check(&[Choice::Go], Choice::Go)?;
        ensure!(page.title.starts_with("Repair ") && !installed(plan)?);
        partial.apply()?;
        drop(partial);
        untouched()?;
    }
    ensure!(review(plan, |_| Ok(true))? == Some(Action::Remove));
    ensure!(!present(&plan.shortcut)? && !installed(plan)?);
    moved(plan, Action::Remove).check(&[], Choice::Stop)?;
    for &(name, _, _) in FILES {
        ensure!(!present(&plan.target.join(name))?);
    }
    untouched()?;
    ensure!(
        review(plan, |page| {
            page.check(&[Choice::Go], Choice::Go)?;
            ensure!(page.title.starts_with("Install ") && page.title.ends_with(" again?"));
            Ok(false)
        })?
        .is_none()
            && !present(&plan.shortcut)?
    );
    let guide = backup.join("START HERE.txt.saved");
    fs::write(&guide, &changed)?;
    ensure!(Review::open(plan).is_err() && !present(&plan.shortcut)?);
    fs::write(&guide, original)?;
    // A changed Start menu must never be overwritten during restore.
    fs::write(&plan.shortcut, b"unrelated")?;
    ensure!(Review::open(plan).is_err() && fs::read(&plan.shortcut)? == b"unrelated");
    publish(&plan.shortcut, &plan.shortcut.with_extension("test"))?;
    let restore = Review::open(plan)?;
    ensure!(
        restore.action == Action::Restore && restore.entries.last().unwrap().live == plan.shortcut
    );
    for e in &restore.entries[..8] {
        relocate(&e.file, e.destination())?;
    }
    drop(restore);
    ensure!(review(plan, |_| Ok(true))? == Some(Action::Recover));
    ensure!(review(plan, |_| Ok(true))? == Some(Action::Remove));
    ensure!(review(plan, |_| Ok(true))? == Some(Action::Restore));
    moved(plan, Action::Restore).check(&[Choice::Open], Choice::Open)?;
    verify(&plan.target)?;
    // A shortcut deleted by hand changes the words, not the way in.
    let aside = backup.join("shortcut.test");
    publish(&plan.shortcut, &aside)?;
    ensure!(installed(plan)? && already(plan)?.text.contains("shortcut is missing"));
    publish(&aside, &plan.shortcut)?;
    ensure!(
        fs::read(&plan.shortcut)? == link
            && fs::read(backup.join("unrelated.txt"))? == b"keep this"
    );
    untouched()?;
    println!(
        "Reversible removal passed. Every window, cancel, locks, changed files, collision rollback, every interruption point, partial restore and both profiles checked."
    );
    Ok(())
}

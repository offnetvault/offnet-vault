//! Reversible, per-version maintenance. Only the original fixed filenames
//! and shortcut can move. Profiles and unrelated files are never enumerated.
use super::*;
use std::{
    mem::{offset_of, size_of},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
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

fn pin_dir(path: &Path) -> Result<File> {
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
        names.sort_by_key(|(name, _, _)| *name != "Offline Vault.exe");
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
            let held = backup.join(format!("{}.saved", name.replace('/', "_")));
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

    fn prompt(&self, plan: &Plan) -> String {
        let question = match self.action {
            Action::Remove => "Remove this program and its Start menu shortcut?",
            Action::Restore => "Restore this program and its Start menu shortcut?",
            Action::Recover => "A move was interrupted. Restore these remaining files?",
        };
        let summary = if self.action == Action::Remove {
            "Setup saves these files locally. This does not free disk space. Keep the backup folder and run this Setup again to restore."
        } else {
            "Setup will return these files to their original locations. It will not overwrite files or start Vault."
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
        format!(
            "{question}\n{NAME}  •  Unsigned build\n\nProgram folder\n{}\n\nFiles\n{}\n\nStart menu shortcut\n{shortcut}\n\nBackup folder\n{}\n\n{summary}\n\nThe library, downloads, both profiles, settings, verification records and other files stay in place. Choose No to cancel.",
            plan.target.display(),
            if list.is_empty() {
                "Already in place"
            } else {
                &list
            },
            plan.target.join(HOLD).display()
        )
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

fn review(plan: &Plan, approve: impl FnOnce(&str) -> bool) -> Result<Option<Action>> {
    let session = Review::open(plan)?;
    if !approve(&session.prompt(plan)) {
        return Ok(None);
    }
    session.apply()?;
    Ok(Some(session.action))
}

pub(super) fn run(plan: &Plan) -> Result<()> {
    let result = review(plan, |prompt| unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(prompt),
            TITLE,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        ) == IDYES
    })?;
    let text = match result {
        None => return Ok(()),
        Some(Action::Remove) => format!(
            "{NAME} was moved to Setup backup. Your library and settings stayed in place.\n\nKeep this folder and reopen this version of Setup to restore.\n{}",
            plan.target.join(HOLD).display()
        ),
        Some(_) => format!(
            "{NAME} was restored. You can open it from the Start menu. Your library and settings stayed in place."
        ),
    };
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            TITLE,
            MB_OK | MB_ICONINFORMATION,
        );
    }
    Ok(())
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
    let mut shown = String::new();
    ensure!(
        review(plan, |s| {
            shown = s.to_string();
            false
        })?
        .is_none()
    );
    ensure!(
        shown.contains("Remove")
            && shown.contains("library")
            && shown.contains(&plan.shortcut.display().to_string())
    );
    for &(name, _, _) in FILES {
        ensure!(shown.contains(name));
    }
    verify(&plan.target)?;
    ensure!(fs::read(&plan.shortcut)? == link);
    for profile in [&state, &preview] {
        let locked = File::create_new(profile.join("instance.lock"))?;
        ensure!(Review::open(plan).is_err());
        drop(locked);
    }
    let held_open = File::open(app.join("OfflineVault.exe"))?;
    ensure!(Review::open(plan).is_err());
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
        Review::open(plan).is_err() && fs::read(plan.target.join("START HERE.txt"))? == changed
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
        partial.apply()?;
        drop(partial);
        untouched()?;
    }
    ensure!(review(plan, |_| true)? == Some(Action::Remove));
    ensure!(!present(&plan.shortcut)?);
    for &(name, _, _) in FILES {
        ensure!(!present(&plan.target.join(name))?);
    }
    untouched()?;
    ensure!(review(plan, |_| false)?.is_none() && !present(&plan.shortcut)?);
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
    ensure!(review(plan, |_| true)? == Some(Action::Recover));
    ensure!(review(plan, |_| true)? == Some(Action::Remove));
    ensure!(review(plan, |_| true)? == Some(Action::Restore));
    verify(&plan.target)?;
    ensure!(
        fs::read(&plan.shortcut)? == link
            && fs::read(backup.join("unrelated.txt"))? == b"keep this"
    );
    untouched()?;
    println!(
        "Reversible removal passed. Preview, cancel, locks, changed files, collision rollback, every interruption point, partial restore and both profiles checked."
    );
    Ok(())
}

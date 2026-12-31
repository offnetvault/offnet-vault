//! How the launcher checks and starts its service on Windows.
use anyhow::{Context, Result, ensure};
use std::{
    fs, io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
};

pub const PROGRAM: &str = "OffNetVault.exe";
// Opening the program inside a ZIP copies only that one file.
pub const NO_FOLDER: &str = "Vault cannot find its App folder.\n\nDid you open it inside the ZIP? Extract the whole ZIP first, then open OffNet Vault.exe in the extracted folder. Keep the App folder beside it.";

pub fn open(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ, deny replacement and writes during startup
        .custom_flags(0x00200000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(path)
}
pub fn is_link(info: &fs::Metadata) -> bool {
    info.file_attributes() & 0x400 != 0
}
pub fn on_a_drive(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        && path.is_absolute()
}
pub fn shift_pressed() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
    // SAFETY: reads the state of one key.
    unsafe { GetAsyncKeyState(VK_SHIFT.0.into()) < 0 }
}

// Keep the checked files open through process creation. Never read a digest
// supplied beside the service or accept a program path from the caller.
pub struct VerifiedApp {
    folder: PathBuf,
    _locks: Vec<fs::File>,
}
impl VerifiedApp {
    /// A console program, so ask for no extra console window behind Vault.
    pub fn hidden(&self) -> Command {
        let mut cmd = self.command();
        cmd.creation_flags(0x08000000);
        cmd
    }
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(self.folder.join(PROGRAM));
        cmd.current_dir(&self.folder);
        cmd
    }
}

pub fn checked_folder(folder: PathBuf) -> Result<VerifiedApp> {
    crate::prerequisites::check()?;
    let mut locks = Vec::new();
    let mut dirs = vec![folder.as_path()];
    if let Some(parent) = folder.parent()
        && parent.file_name().is_some_and(|n| n == "Project")
    {
        dirs.push(parent);
    }
    for dir in dirs.into_iter().rev() {
        let handle = fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(3) // deny directory rename
            .custom_flags(0x02000000 | 0x00200000) // BACKUP_SEMANTICS | OPEN_REPARSE_POINT
            .open(dir)
            .context("Missing or unavailable application folder.")?;
        let meta = handle.metadata()?;
        ensure!(
            meta.is_dir() && !is_link(&meta),
            "Keep the program in its original folder without links."
        );
        locks.push(handle);
    }
    locks.push(super::verify(&folder, PROGRAM, env!("VAULT_SERVICE_SHA"))?);
    for entry in include_str!("../../native/runtime.sha256").lines() {
        let (hash, name) = entry.split_once(' ').context("Invalid runtime list")?;
        locks.push(super::verify(&folder, name, hash)?);
    }
    Ok(VerifiedApp {
        folder,
        _locks: locks,
    })
}

#[cfg(test)]
pub fn copy_build(build: &Path, folder: &Path) -> Result<()> {
    fs::copy(build.join("offnet-vault.exe"), folder.join(PROGRAM))?;
    for entry in include_str!("../../native/runtime.sha256").lines() {
        let (_, name) = entry.split_once(' ').context("Invalid runtime list")?;
        fs::copy(build.join(name), folder.join(name))?;
    }
    Ok(())
}

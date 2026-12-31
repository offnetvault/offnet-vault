//! How the launcher checks and starts its service on Linux.
use anyhow::{Context, Result, ensure};
use std::{
    fs, io,
    os::{
        fd::AsRawFd,
        unix::{fs::OpenOptionsExt, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::Command,
};

pub const PROGRAM: &str = "OffNetVault";
pub const NO_FOLDER: &str = "Vault cannot find its App folder.\n\nUnpack the whole download first, then open offnet-vault in the unpacked folder. Keep the App folder beside it.";

pub fn open(path: &Path) -> io::Result<fs::File> {
    // Never follow a link, and never wait for something that is not a file.
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}
pub fn is_link(info: &fs::Metadata) -> bool {
    info.is_symlink()
}
pub fn on_a_drive(path: &Path) -> bool {
    path.is_absolute()
}
pub fn shift_pressed() -> bool {
    false
}

// Never read a digest supplied beside the service or accept a program path
// from the caller.
pub struct VerifiedApp {
    folder: PathBuf,
    program: fs::File,
}
impl VerifiedApp {
    pub fn hidden(&self) -> Command {
        self.command()
    }
    /// Linux cannot lock a file against changes. Start the checked file itself,
    /// even if its name belongs to another one by now.
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(format!("/proc/self/fd/{}", self.program.as_raw_fd()));
        cmd.arg0(self.folder.join(PROGRAM))
            .current_dir(&self.folder);
        cmd
    }
}

pub fn checked_folder(folder: PathBuf) -> Result<VerifiedApp> {
    let info =
        fs::symlink_metadata(&folder).context("Missing or unavailable application folder.")?;
    ensure!(
        info.is_dir(),
        "Keep the program in its original folder without links."
    );
    let program = super::verify(&folder, PROGRAM, env!("VAULT_SERVICE_SHA"))?;
    Ok(VerifiedApp { folder, program })
}

#[cfg(test)]
pub fn copy_build(build: &Path, folder: &Path) -> Result<()> {
    fs::copy(build.join("offnet-vault"), folder.join(PROGRAM))?;
    Ok(())
}

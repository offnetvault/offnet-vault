use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

pub struct Service {
    child: Child,
    output: Receiver<String>,
    pub origin: String,
    pub window_key: String,
}
fn verify(dir: &Path, name: &str, digest: &str) -> Result<fs::File> {
    let mut f = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ, deny replacement and writes during startup
        .custom_flags(0x00200000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(dir.join(name))
        .with_context(|| format!("Missing or unavailable {name}"))?;
    let info = f.metadata()?;
    ensure!(
        info.is_file() && info.file_attributes() & 0x400 == 0 && info.len() < 128 * 1024 * 1024,
        "Unexpected file or link for {name}"
    );
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    ensure!(
        format!("{:X}", h.finalize()) == digest,
        "{name} does not match this desktop release. Keep the app files together."
    );
    Ok(f)
}

// Reader and interactive tests use this pinned public manual with disposable settings.
pub fn copy_sample(dir: &Path) -> Result<()> {
    const PATH: &str = "Library/devdocs_en_python_2026-10.zim";
    let vault =
        PathBuf::from(std::env::var_os("OFFLINE_VAULT_TEST_ROOT").context(
            "Set OFFLINE_VAULT_TEST_ROOT to the local test library for the reader check.",
        )?);
    ensure!(
        matches!(vault.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
            && vault.is_absolute(),
        "The reader test requires a local drive path"
    );
    let input = vault.join(PATH);
    ensure!(
        fs::metadata(&input)?.len() == 4_775_641,
        "The test manual changed"
    );
    fs::create_dir_all(dir.join("Library"))?;
    fs::copy(input, dir.join(PATH))?;
    verify(
        dir,
        PATH,
        "F9AC72BB99C0B29F57DDFF1C686E83B63B35568D35DC58B63BDD7EF554A83009",
    )?;
    Ok(())
}
fn locate() -> Result<VerifiedApp> {
    let exe = std::env::current_exe()?;
    let base = exe.parent().context("Missing application directory")?;
    let folder = [
        base.join("Project/App"),
        base.join("App"),
        base.to_path_buf(),
    ]
    .into_iter()
    .find(|p| p.join("OfflineVault.exe").is_file())
    .context(
        // Opening the program inside a ZIP copies only that one file.
        "Vault cannot find its App folder.\n\nDid you open it inside the ZIP? Extract the whole ZIP first, then open Offline Vault.exe in the extracted folder. Keep the App folder beside it.",
    )?;
    checked_folder(folder)
}

// Keep the checked files open through process creation. Never read a digest
// supplied beside the service or accept a program path from the caller.
pub(super) struct VerifiedApp {
    folder: PathBuf,
    _locks: Vec<fs::File>,
}
impl VerifiedApp {
    pub(super) fn command(&self) -> Command {
        let mut cmd = Command::new(self.folder.join("OfflineVault.exe"));
        cmd.current_dir(&self.folder);
        cmd
    }
}

pub(super) fn checked_folder(folder: PathBuf) -> Result<VerifiedApp> {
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
            meta.is_dir() && meta.file_attributes() & 0x400 == 0,
            "Keep the program in its original folder without links."
        );
        locks.push(handle);
    }
    locks.push(verify(
        &folder,
        "OfflineVault.exe",
        env!("VAULT_SERVICE_SHA"),
    )?);
    for entry in include_str!("../native/runtime.sha256").lines() {
        let (hash, name) = entry.split_once(' ').context("Invalid runtime list")?;
        locks.push(verify(&folder, name, hash)?);
    }
    Ok(VerifiedApp {
        folder,
        _locks: locks,
    })
}
fn ready(line: &str) -> Option<String> {
    let port = line
        .strip_prefix(concat!(
            "VAULT_READY ",
            env!("CARGO_PKG_VERSION"),
            " http://127.0.0.1:"
        ))?
        .parse::<u16>()
        .ok()?;
    (port > 0).then(|| format!("http://127.0.0.1:{port}"))
}
impl Service {
    pub fn launch(preview: bool, test: Option<&Path>) -> Result<Self> {
        Self::start(locate()?, preview || test.is_some(), test)
    }

    #[cfg(test)]
    pub fn fixture(dir: &tempfile::TempDir, empty: bool, preview: bool) -> Result<Self> {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        // The installed app can be older than the development test binary.
        // Keep the service and reader DLLs within the temporary fixture.
        let build = project.join("target/release");
        let folder = dir.path().join("App");
        fs::create_dir(&folder)?;
        fs::copy(
            build.join("offline-vault.exe"),
            folder.join("OfflineVault.exe"),
        )?;
        for entry in include_str!("../native/runtime.sha256").lines() {
            let (_, name) = entry.split_once(' ').context("Invalid runtime list")?;
            fs::copy(build.join(name), folder.join(name))?;
        }
        Self::start(
            checked_folder(folder)?,
            preview,
            (!empty).then_some(dir.path()),
        )
    }

    #[cfg(test)]
    pub fn reopen_fixture(dir: &Path, preview: bool) -> Result<Self> {
        Self::start(checked_folder(dir.join("App"))?, preview, Some(dir))
    }

    #[cfg(test)]
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn ensure_running(&mut self) -> Result<()> {
        ensure!(
            self.child.try_wait()?.is_none(),
            "The local service stopped. Reopen Offline Vault to check your library."
        );
        Ok(())
    }

    fn start(app: VerifiedApp, preview: bool, test: Option<&Path>) -> Result<Self> {
        let mut cmd = app.command();
        cmd.arg("--desktop-host")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Shift only asks for the chooser. Never override Preview or a test root.
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
        if !preview
            && test.is_none()
            && (std::env::args().nth(1).as_deref() == Some("--setup")
                || unsafe { GetAsyncKeyState(VK_SHIFT.0.into()) } < 0)
        {
            cmd.arg("--setup");
        }
        if preview {
            cmd.arg("--preview");
        }
        if let Some(dir) = test {
            fs::create_dir_all(dir.join("Kit"))?;
            let catalog = dir.join("Kit/catalog.json");
            let fixture = include_bytes!("../assets/catalog.json");
            if catalog.try_exists()? {
                ensure!(fs::read(&catalog)? == fixture, "Changed test catalog");
            } else {
                fs::write(catalog, fixture)?;
            }
            cmd.arg("--root")
                .arg(dir)
                .arg("--state")
                .arg(dir.join("State"));
        }
        // This is a per-launch capability, separate from the library POST token.
        let mut random = [0u8; 32];
        getrandom::fill(&mut random)
            .map_err(|_| anyhow::anyhow!("Could not start a private session"))?;
        let window_key: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut child = cmd.spawn().context("Starting the local Vault service")?;
        let reader = BufReader::new(child.stdout.take().context("Service output")?);
        let (tx, output) = mpsc::channel();
        std::thread::spawn(move || {
            for line in reader.lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut host = Self {
            child,
            output,
            origin: String::new(),
            window_key,
        };
        let input = host.child.stdin.as_mut().context("Service input")?;
        writeln!(input, "WINDOW {}", host.window_key)?;
        input.flush()?;
        match host.output.recv_timeout(Duration::from_secs(20)) {
            Ok(line) => host.origin = ready(&line).context("Unexpected response from Vault")?,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                bail!("The local service took too long to start. Check the archive drive.")
            }
            Err(_) => bail!("{}", host.error()),
        }
        Ok(host)
    }
    pub fn request_close(&mut self) -> Result<()> {
        writeln!(
            self.child.stdin.as_mut().context("Vault is closing")?,
            "CLOSE"
        )?;
        Ok(())
    }
    fn error(&mut self) -> String {
        let message = self
            .child
            .stderr
            .take()
            .and_then(|s| BufReader::new(s).lines().next()?.ok())
            .unwrap_or_default();
        if message.contains("already open") {
            return "This library is already open. Switch to the existing Vault window or stop its server in Library guide before reopening.".into();
        }
        if message.contains("--root") {
            return "The archive drive is unavailable. Reconnect the drive containing OfflineVault and try again.".into();
        }
        format!("The local service stopped. {message}")
    }
    pub fn poll(&mut self) -> Result<Signal> {
        if let Some(exit) = self.child.try_wait()? {
            ensure!(exit.success(), "{}", self.error());
            return Ok(Signal::Done);
        }
        match self.output.try_recv().as_deref() {
            Ok(line) if line.starts_with("VAULT_ALERT ") => {
                Ok(crate::alerts::Alert::parse(line).map_or(Signal::Running, Signal::Finished))
            }
            Ok("VAULT_REQUEST_CLOSE") => Ok(Signal::RequestClose),
            Ok("VAULT_BUSY") => Ok(Signal::Busy),
            Ok("VAULT_CLOSING") => Ok(Signal::Closing),
            _ => Ok(Signal::Running),
        }
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        // Release just our pipe. The engine drains any in-flight write on EOF.
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}
pub enum Signal {
    RequestClose,
    Finished(crate::alerts::Alert),
    Running,
    Busy,
    Closing,
    Done,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_current_local_service() {
        let start = concat!(
            "VAULT_READY ",
            env!("CARGO_PKG_VERSION"),
            " http://127.0.0.1:"
        );
        assert_eq!(
            ready(&format!("{start}41234")).as_deref(),
            Some("http://127.0.0.1:41234")
        );
        for invalid in ["0", "65536", "4040/path", "1@elsewhere"] {
            assert!(ready(&format!("{start}{invalid}")).is_none())
        }
        assert!(ready("VAULT_READY old http://127.0.0.1:8080").is_none())
    }
}

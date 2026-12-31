//! Fixed browser entry points. No WebView, custom arguments or path search.
use crate::engine;
use anyhow::{Context, Result};
use std::process::ExitCode;
#[cfg(windows)]
use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler,
};

pub(super) struct Mode {
    folder: &'static str,
    args: &'static [&'static str],
}

// Let the console service handle Ctrl+C and flush its own settings. This
// handler is local to the launcher and does not change child signal handling.
#[cfg(windows)]
unsafe extern "system" fn console_event(event: u32) -> windows::core::BOOL {
    matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT).into()
}

impl Mode {
    pub(super) fn parse(args: &[String]) -> Option<Self> {
        let [flag] = args else { return None };
        const OPEN: &[&str] = &["--open"];
        const PREVIEW: &[&str] = &["--preview", "--port", "8748"];
        let (folder, args) = match flag.as_str() {
            "--browser" => ("App", OPEN),
            "--browser-preview" => ("App", PREVIEW),
            "--project-browser" => ("Project/App", OPEN),
            "--project-preview" => ("Project/App", PREVIEW),
            "--project-reader" => (
                "Project/App",
                &["--preview", "--temporary", "--port", "8749"][..],
            ),
            "--project-export" => ("Project/App", &["--export-legacy"][..]),
            _ => return None,
        };
        Some(Self { folder, args })
    }

    fn verify(&self) -> Result<engine::VerifiedApp> {
        let exe = std::env::current_exe()?;
        let base = exe.parent().context("Missing application directory.")?;
        engine::checked_folder(base.join(self.folder))
    }

    // The service takes the place of the launcher and keeps its terminal.
    #[cfg(not(windows))]
    fn start(&self, app: engine::VerifiedApp) -> Result<ExitCode> {
        use std::os::unix::process::CommandExt;
        Err(app.command().args(self.args).exec())
            .context("Could not start the verified local service.")
    }

    #[cfg(windows)]
    fn start(&self, app: engine::VerifiedApp) -> Result<ExitCode> {
        let status = app
            .command()
            .args(self.args)
            .status()
            .context("Could not start the verified local service.")?;
        if status.code() == Some(3) && self.args == ["--open"] {
            return Ok(ExitCode::from(3));
        }
        anyhow::ensure!(status.success(), "The local service stopped with {status}.");
        Ok(ExitCode::SUCCESS)
    }

    pub(super) fn run(self) -> ExitCode {
        // A launcher started from a batch file is a Windows GUI executable.
        // Rejoin its terminal if available, retaining redirected I/O for tests.
        #[cfg(windows)]
        unsafe {
            if AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
                let _ = SetConsoleCtrlHandler(Some(console_event), true);
            }
        }
        // cmd.exe can discard a GUI program's stderr when its own output is
        // redirected. Give scripts a distinct result for pre-launch failures.
        let app = match self.verify() {
            Ok(app) => app,
            Err(e) => {
                eprintln!("OffNet Vault: {e:#}");
                #[cfg(windows)]
                if e.is::<crate::prerequisites::Unavailable>() {
                    // cmd can hide stderr for a GUI launcher. Show the same
                    // dependency diagnosis for both original and ZIP scripts.
                    crate::window::explain(&e);
                    return ExitCode::from(4);
                }
                return ExitCode::from(2);
            }
        };
        match self.start(app) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("OffNet Vault: {e:#}");
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_modes_keep_origins_and_profiles_separate() {
        for (flag, folder, expected) in [
            ("--browser", "App", "--open"),
            ("--browser-preview", "App", "--preview --port 8748"),
            ("--project-browser", "Project/App", "--open"),
            ("--project-preview", "Project/App", "--preview --port 8748"),
            (
                "--project-reader",
                "Project/App",
                "--preview --temporary --port 8749",
            ),
            ("--project-export", "Project/App", "--export-legacy"),
        ] {
            let mode = Mode::parse(&[flag.into()]).unwrap();
            assert_eq!(mode.folder, folder);
            assert_eq!(mode.args.join(" "), expected);
            assert!(Mode::parse(&[flag.into(), "--root".into()]).is_none());
        }
        assert!(Mode::parse(&[]).is_none());
        assert!(Mode::parse(&["--open".into()]).is_none());
    }
}

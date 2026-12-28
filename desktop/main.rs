#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod alerts;
#[cfg(windows)]
mod browser;
#[cfg(windows)]
mod browser_start;
#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod prerequisites;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Some(mode) = browser_start::Mode::parse(&args) {
        return mode.run();
    }
    let reader = args == ["--self-test-reader"];
    let test = reader || args == ["--self-test"];
    let preview = args == ["--preview"];
    let result = if args.is_empty() || args == ["--setup"] || preview || test {
        window::launch(preview || test, test, reader)
    } else {
        Err(anyhow::anyhow!(
            "Use Offline Vault.exe, --setup, --preview or --self-test."
        ))
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e:#}");
            if !test {
                window::alert(None, &format!("{e:#}"));
            }
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The Offline Vault desktop window currently requires Windows.")
}

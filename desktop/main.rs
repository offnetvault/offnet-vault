#![cfg_attr(windows, windows_subsystem = "windows")]

mod alerts;
mod browser_start;
mod checks;
mod engine;
mod rules;

#[cfg(windows)]
mod browser;
#[cfg(windows)]
mod prerequisites;
#[cfg(windows)]
mod window;

#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
use linux as window;

#[cfg(windows)]
const USAGE: &str = "Use OffNet Vault.exe, --setup, --preview or --self-test.";
#[cfg(not(windows))]
const USAGE: &str =
    "Use offnet-vault, --setup, --preview, --browser, --browser-preview or --self-test.";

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
        Err(anyhow::anyhow!(USAGE))
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e:#}");
            if !test {
                window::explain(&e);
            }
            std::process::ExitCode::FAILURE
        }
    }
}

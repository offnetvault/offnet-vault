//! Fresh setup only. No browser environment, runtime installer, registry
//! changes or network lookup. Maintenance does not need a fresh copy's space.
use super::*;
use webview2_com::{
    Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND, Storage::FileSystem::GetDiskFreeSpaceExW,
        UI::WindowsAndMessaging::MB_ICONWARNING,
    },
    core::{HRESULT, PWSTR},
};

const MIB: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Runtime {
    Found(String),
    Missing,
    Unknown,
}

impl Runtime {
    fn from_probe(result: Result<String, HRESULT>) -> Self {
        match result {
            // Use only a normal four-part numeric version in the prompt.
            // Preview channels and unrecognized results are inconclusive.
            Ok(v)
                if v.len() <= 43
                    && v.split('.').count() == 4
                    && v.split('.').all(|n| {
                        !n.is_empty()
                            && n.bytes().all(|b| b.is_ascii_digit())
                            && n.parse::<u32>().is_ok()
                    })
                    && !v.starts_with('0') =>
            {
                Self::Found(v)
            }
            Err(hr) if hr == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => Self::Missing,
            _ => Self::Unknown,
        }
    }

    fn local() -> Self {
        let mut value = PWSTR::null();
        // SAFETY: use the desktop's default local loader with a valid output
        // pointer. Take ownership of any returned task-allocated string once.
        let result =
            unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut value) };
        let version = if value.is_null() {
            String::new()
        } else {
            take_pwstr(value)
        };
        Self::from_probe(result.map(|_| version).map_err(|e| e.code()))
    }

    fn note(&self) -> String {
        match self {
            Self::Found(v) => format!(
                "WebView2 {v} found. Desktop launch checks private browsing support."
            ),
            Self::Missing => "WebView2 was not found. The desktop needs it. You can still install and use the browser edition.".into(),
            Self::Unknown => "Windows could not confirm WebView2. The desktop may not open. You can still use the browser edition.".into(),
        }
    }
}

fn available(dir: &Path) -> Option<u64> {
    let path = HSTRING::from(dir.as_os_str());
    let mut bytes = 0;
    // SAFETY: borrow a checked local directory and request only the value
    // available to this account, which may differ from total free space.
    unsafe { GetDiskFreeSpaceExW(&path, Some(&mut bytes), None, None) }.ok()?;
    Some(bytes)
}

#[derive(Clone)]
struct Space {
    need: u64,
    free: Option<u64>,
}

impl Space {
    fn line(&self, label: &str) -> Result<String> {
        let mib = self.need.div_ceil(MIB);
        let Some(bytes) = self.free else {
            return Ok(format!(
                "{label} · {mib} MiB estimated. Free space unknown. Check this drive in File Explorer before choosing Yes."
            ));
        };
        let free = if bytes >= 1024 * MIB {
            format!("{:.1} GiB", bytes as f64 / (1024 * MIB) as f64)
        } else {
            format!("{} MiB", bytes / MIB)
        };
        ensure!(
            bytes >= self.need,
            "Not enough space for {label}. Setup needs about {mib} MiB. Windows reports {free} available.\n\nFree space on that drive and reopen Setup. No program files were copied."
        );
        Ok(format!("{label} · {mib} MiB estimated, {free} available."))
    }
}

#[derive(Clone)]
struct Report {
    program: Space,
    menu: Option<Space>,
    runtime: Runtime,
}

impl Report {
    fn measure(plan: &Plan) -> Result<Self> {
        Self::inspect(plan, crate::prerequisites::check)
    }

    fn inspect(
        plan: &Plan,
        check: impl FnOnce() -> Result<(), crate::prerequisites::Unavailable>,
    ) -> Result<Self> {
        // Check before calling the WebView2 loader. Neither desktop nor the
        // separate browser can run the service without its native libraries.
        check()?;
        let base = plan.target.parent().context("Missing local folder")?;
        let menu = plan.shortcut.parent().context("Missing Start menu")?;
        checked_parent(base)?;
        checked_parent(menu)?;
        // The staged folder is renamed in place. Count the kit once, the
        // 32-byte record and the upper limit used for the shortcut.
        let program = FILES
            .iter()
            .map(|(_, data, _)| data.len() as u64)
            .sum::<u64>()
            + 32;
        let separate = base.components().next() != menu.components().next();
        Ok(Self {
            program: Space {
                need: program.div_ceil(MIB) * MIB + if separate { 0 } else { MIB },
                free: available(base),
            },
            menu: separate.then(|| Space {
                need: MIB,
                free: available(menu),
            }),
            runtime: Runtime::local(),
        })
    }

    fn uncertain(&self) -> bool {
        self.program.free.is_none() || self.menu.as_ref().is_some_and(|s| s.free.is_none())
    }

    fn space(&self, plan: &Plan) -> Result<String> {
        let drive = |path: &Path| path.ancestors().last().unwrap().display().to_string();
        let mut text = self
            .program
            .line(&format!("Program on {}", drive(&plan.target)))?;
        if let Some(menu) = &self.menu {
            text.push('\n');
            text.push_str(&menu.line(&format!("Shortcut on {}", drive(&plan.shortcut)))?);
        }
        Ok(text)
    }

    fn prompt(&self, plan: &Plan) -> Result<String> {
        let maintenance = if self.menu.is_some() {
            "The shortcut is on a different drive. Reversible removal through Setup will be unavailable."
        } else {
            "Keep this Setup file to remove or restore the program later."
        };
        Ok(format!(
            "Install {NAME} for this Windows account?\nUnsigned build\n\nProgram folder\n{}\nStart menu shortcut\n{}\n\nVisual C++ x64 runtime files found.\n{}\nLeave extra space for settings, browser data and your library.\n\n{}\nTo use your browser, run Open Vault.cmd in the program folder.\n\nSetup does not download anything, start Vault or import settings. Existing libraries stay in place. {maintenance}\n\nContinue?",
            plan.target.display(),
            plan.shortcut.display(),
            self.space(plan)?,
            self.runtime.note()
        ))
    }

    fn completion(&self, plan: &Plan, link: bool) -> String {
        let start = match (&self.runtime, link) {
            (Runtime::Found(_), true) => format!(
                "Open {NAME} from the Start menu. If the desktop cannot start, run Open Vault.cmd in the folder below."
            ),
            (Runtime::Found(_), false) => {
                "The shortcut could not be created. Open Offline Vault.exe or Open Vault.cmd in the folder below.".into()
            }
            (_, true) => {
                "Run Open Vault.cmd in the folder below to use the browser edition. The Start menu shortcut opens the desktop, which needs WebView2.".into()
            }
            (_, false) => {
                "The shortcut could not be created. Run Open Vault.cmd in the folder below to use the browser edition.".into()
            }
        };
        format!(
            "{NAME} is installed.\n\n{start}\n\n{}\n\nFor a first library, choose Create a Vault and pick a separate folder for your files.",
            plan.target.display()
        )
    }
}

fn review(
    plan: &Plan,
    mut inspect: impl FnMut() -> Result<Report>,
    approve: impl FnOnce(&str, bool) -> bool,
) -> Result<Option<String>> {
    let first = inspect()?;
    let warning = first.uncertain() || !matches!(first.runtime, Runtime::Found(_));
    if !approve(&first.prompt(plan)?, warning) {
        return Ok(None);
    }
    // No writes before approval. Recheck the fixed locations and the
    // available space just before staging, including separate menu drives.
    let latest = inspect()?;
    latest.space(plan)?;
    ensure!(
        first.runtime == latest.runtime
            && first.program.free.is_some() == latest.program.free.is_some()
            && first.menu.as_ref().map(|s| s.free.is_some())
                == latest.menu.as_ref().map(|s| s.free.is_some()),
        "The Windows checks changed during review. Reopen Setup to see the current result. No program files were copied."
    );
    let link = plan.install()?;
    Ok(Some(latest.completion(plan, link)))
}

pub(super) fn install(plan: &Plan) -> Result<Option<String>> {
    review(
        plan,
        || Report::measure(plan),
        |prompt, warning| {
            let icon = if warning {
                MB_ICONWARNING
            } else {
                MB_ICONINFORMATION
            };
            // SAFETY: the prompt is borrowed for this synchronous dialog.
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(prompt),
                    TITLE,
                    MB_YESNO | MB_DEFBUTTON2 | icon,
                ) == IDYES
            }
        },
    )
}

// The caller created an empty disposable program folder and menu. The
// successful missing-runtime trial supplies the copy used by removal tests.
pub(super) fn self_test(plan: &Plan) -> Result<()> {
    let local = Report::measure(plan)?;
    ensure!(local.menu.is_none() && local.program.free.is_some());
    let total = FILES
        .iter()
        .map(|(_, data, _)| data.len() as u64)
        .sum::<u64>();
    ensure!(local.program.need >= total + MIB && local.program.need < total + 3 * MIB);
    let live_prompt = local.prompt(plan)?;
    ensure!(live_prompt.contains("Visual C++ x64 runtime files found."));
    // Substitute a failed file check, never rename a Windows DLL for a test.
    for after_review in [false, true] {
        let mut probes = 0;
        let mut asked = false;
        let result = review(
            plan,
            || {
                probes += 1;
                if after_review && probes == 1 {
                    return Ok(local.clone());
                }
                Report::inspect(plan, crate::prerequisites::missing_fixture)
            },
            |_, _| {
                asked = true;
                true
            },
        );
        let message = result.unwrap_err().to_string();
        ensure!(
            asked == after_review
                && message.contains("MSVCP140.dll")
                && !message.contains("Open Vault.cmd")
        );
        ensure!(!plan.target.exists() && !plan.shortcut.exists());
    }
    println!(
        "Visual C++ checks passed. Local x64 files present, simulated missing file before and after approval blocked copying."
    );
    let detected = match local.runtime {
        Runtime::Found(_) => "found",
        Runtime::Missing => "missing",
        Runtime::Unknown => "inconclusive",
    };
    println!(
        "Local Setup probe reported WebView2 {detected}, estimate {} MiB.",
        local.program.need / MIB
    );
    ensure!(live_prompt.contains("available") && live_prompt.contains("WebView2"));
    let mut ready = local.clone();
    ready.runtime = Runtime::from_probe(Ok("130.0.1234.56".into()));
    ready.program.free = Some(ready.program.need);
    ensure!(ready.prompt(plan)?.contains("130.0.1234.56 found"));
    ensure!(ready.completion(plan, true).contains("Start menu"));
    ensure!(ready.completion(plan, false).contains("Open Vault.cmd"));
    for version in ["", "unexpected\ntext", "0.0.0.0", "135.1", "135.2.3.4 beta"] {
        ensure!(Runtime::from_probe(Ok(version.into())) == Runtime::Unknown);
    }
    ensure!(Runtime::from_probe(Err(HRESULT::from_win32(5))) == Runtime::Unknown);
    let mut missing = ready.clone();
    missing.runtime = Runtime::from_probe(Err(HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0)));
    ensure!(missing.runtime == Runtime::Missing);
    let mut unsure = ready.clone();
    unsure.runtime = Runtime::Unknown;
    unsure.program.free = None;
    ensure!(unsure.prompt(plan)?.contains("File Explorer"));
    let mut other = ready.clone();
    other.menu = Some(Space {
        need: MIB,
        free: Some(MIB),
    });
    ensure!(other.prompt(plan)?.contains("different drive"));
    for (case, warning) in [
        (&ready, false),
        (&missing, true),
        (&unsure, true),
        (&other, false),
    ] {
        let mut seen = false;
        let result = review(
            plan,
            || Ok(case.clone()),
            |prompt, w| {
                seen = w == warning
                    && prompt.contains("Open Vault.cmd")
                    && prompt.contains(&plan.target.display().to_string())
                    && prompt.contains(&plan.shortcut.display().to_string());
                false
            },
        )?;
        ensure!(seen && result.is_none());
    }
    let mut low = ready.clone();
    low.program.free = Some(low.program.need - 1);
    let mut full_menu = other.clone();
    full_menu.menu.as_mut().unwrap().free = Some(0);
    for case in [&low, &full_menu] {
        let mut asked = false;
        let result = review(
            plan,
            || Ok(case.clone()),
            |_, _| {
                asked = true;
                false
            },
        );
        ensure!(!asked && result.unwrap_err().to_string().contains("Not enough space"));
    }
    let mut lost = ready.clone();
    lost.program.free = None;
    for (before, after) in [
        (&ready, &low),
        (&ready, &lost),
        (&ready, &missing),
        (&other, &full_menu),
    ] {
        let mut answers = [before.clone(), after.clone()].into_iter();
        let result = review(
            plan,
            || answers.next().context("Unexpected extra probe"),
            |_, _| true,
        );
        ensure!(
            result
                .unwrap_err()
                .to_string()
                .contains("No program files were copied")
        );
    }
    ensure!(!plan.target.exists() && !plan.shortcut.exists());
    let result = review(
        plan,
        || Ok(missing.clone()),
        |prompt, warning| warning && prompt.contains("not found"),
    )?
    .context("Missing runtime blocked browser installation")?;
    ensure!(
        result.contains("Run Open Vault.cmd")
            && plan.shortcut.is_file()
            && plan.target.join("Open Vault.cmd").is_file()
    );
    println!(
        "Setup readiness passed. Local probes, low and unknown space, separate menu, cancellation, changed results and missing runtime fallback checked."
    );
    Ok(())
}

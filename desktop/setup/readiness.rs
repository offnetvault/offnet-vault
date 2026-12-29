//! Fresh setup only. No browser environment, runtime installer, registry
//! changes or network lookup. Maintenance does not need a fresh copy's space.
use super::{
    dialog::{self, Choice, Look, Page},
    *,
};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString, take_pwstr,
};
use windows::{
    Win32::{Foundation::ERROR_FILE_NOT_FOUND, Storage::FileSystem::GetDiskFreeSpaceExW},
    core::{HRESULT, PWSTR},
};

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
const TIB: u64 = 1024 * GIB;
const UNSIGNED: &str = "This build is unsigned, so Windows cannot name its publisher. Install it only if you trust where you got it.";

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

    fn details(&self) -> String {
        match self {
            Self::Found(v) => format!("WebView2 {v} found."),
            Self::Missing => "WebView2 was not found.".into(),
            Self::Unknown => "Windows could not confirm WebView2.".into(),
        }
    }

    // Worth saying up front only when the app window may not open.
    fn problem(&self) -> Option<&'static str> {
        match self {
            Self::Found(_) => None,
            Self::Missing => {
                Some("The app window needs Microsoft Edge WebView2, which this PC does not have.")
            }
            Self::Unknown => Some(
                "The app window needs Microsoft Edge WebView2, and Windows could not confirm that this PC has it.",
            ),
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

// Another copy from Setup keeps its own settings. Mention it, so nobody
// wonders where they went. Only its name is read, and only a plain one.
fn other_version(base: &Path) -> Option<String> {
    let number = |name: &str| {
        let parts: Vec<u32> = name
            .strip_prefix("Offline Vault ")?
            .split('.')
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        (parts.len() == 3).then_some(parts)
    };
    fs::read_dir(base)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|name| name != NAME && base.join(name).join("App/State").is_dir())
        .filter_map(|name| Some((number(&name)?, name)))
        .max()
        .map(|(_, name)| name)
}

#[derive(Clone)]
struct Space {
    need: u64,
    free: Option<u64>,
}

impl Space {
    // The same units as File Explorer, rounded so that need is never too low
    // and free is never too high.
    fn line(&self, what: &str, path: &Path) -> Result<String> {
        let drive = path.ancestors().last().unwrap().display().to_string();
        let drive = drive.trim_end_matches('\\');
        let need = self.need.div_ceil(MIB);
        let Some(bytes) = self.free else {
            return Ok(format!(
                "{what} needs about {need} MB on drive {drive}. Windows could not tell how much is free there, so look at that drive in File Explorer first."
            ));
        };
        let (unit, name) = [(TIB, "TB"), (GIB, "GB"), (MIB, "MB")]
            .into_iter()
            .find(|(unit, _)| bytes >= *unit)
            .unwrap_or((MIB, "MB"));
        let whole = bytes / unit;
        let free = if unit == MIB || whole >= 10 {
            format!("{whole} {name}")
        } else {
            format!("{whole}.{} {name}", bytes % unit * 10 / unit)
        };
        ensure!(
            bytes >= self.need,
            "Not enough space on drive {drive}. Setup needs about {need} MB there and {free} is free.\n\nFree up some space, then open Setup again. No program files were copied."
        );
        Ok(format!(
            "{what} needs about {need} MB on drive {drive}, where {free} is free."
        ))
    }
}

#[derive(Clone)]
struct Report {
    program: Space,
    menu: Option<Space>,
    runtime: Runtime,
    other: Option<String>,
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
            other: other_version(base),
        })
    }

    fn uncertain(&self) -> bool {
        self.program.free.is_none() || self.menu.as_ref().is_some_and(|s| s.free.is_none())
    }

    fn space(&self, plan: &Plan) -> Result<String> {
        let mut text = self.program.line("It", &plan.target)?;
        if let Some(menu) = &self.menu {
            text.push(' ');
            text.push_str(&menu.line("The shortcut", &plan.shortcut)?);
        }
        Ok(text)
    }

    fn page(&self, plan: &Plan) -> Result<Page> {
        let warning = self.uncertain() || self.runtime.problem().is_some();
        let mut text = format!(
            "This adds the program and a Start menu shortcut for your Windows account. {}\n\nNothing is downloaded, and your own files stay as they are.",
            self.space(plan)?
        );
        if let Some(problem) = self.runtime.problem() {
            text.push_str(&format!(
                "\n\n{problem} You can still install Offline Vault and use it in your browser."
            ));
        }
        if let Some(name) = &self.other {
            text.push_str(&format!(
                "\n\n{name} stays on this PC too. The new version starts fresh. Your settings, queue and added items do not move over by themselves."
            ));
        }
        let maintenance = if self.menu.is_some() {
            "The shortcut goes on a different drive, so this Setup will not be able to remove the program for you later."
        } else {
            "Keep this Setup file. It can also remove the program later."
        };
        Ok(Page {
            look: if warning { Look::Warning } else { Look::Vault },
            title: format!("Install {NAME}?"),
            text,
            details: format!(
                "Program folder\n{}\n\nStart menu shortcut\n{}\n\nVisual C++ x64 runtime files found.\n{}\n\nSetup needs no administrator rights, does not change the registry and does not go online. It does not bring over settings from another copy. Leave extra space for your library.\n\nTo use your browser instead of the app window, run Open Vault.cmd in the program folder.\n\n{maintenance}",
                plan.target.display(),
                plan.shortcut.display(),
                self.runtime.details()
            ),
            note: UNSIGNED,
            buttons: vec![(Choice::Go, "&Install")],
            start: if warning { Choice::Stop } else { Choice::Go },
            asks: true,
        })
    }

    fn completion(&self, plan: &Plan, link: bool) -> Page {
        let folder = plan.target.display();
        let problem = self.runtime.problem();
        let mut text = match (problem, link) {
            (Some(problem), _) => format!(
                "{problem} You can use Offline Vault in your browser. Run Open Vault.cmd in this folder:\n{folder}"
            ),
            (None, true) => {
                "Open it from the Start menu any time. You do not need this Setup file for that."
                    .into()
            }
            (None, false) => format!(
                "The Start menu shortcut could not be made. Open Offline Vault.exe in this folder:\n{folder}"
            ),
        };
        text.push_str(&match &self.other {
            Some(name) => format!(
                "\n\nYour settings, queue and added items are still in {name}. START HERE.txt in the program folder shows how to bring them along. Do that before you open the new version."
            ),
            None => "\n\nFirst time? Choose Create a Vault and pick a new folder for your library.".into(),
        });
        let ready = problem.is_none();
        Page {
            look: Look::Vault,
            title: format!("{NAME} is installed"),
            text,
            details: format!(
                "Program folder\n{folder}\n\nIf the app window does not open, run Open Vault.cmd in that folder to use your browser."
            ),
            note: "",
            buttons: if ready {
                vec![(Choice::Open, "&Open now")]
            } else {
                Vec::new()
            },
            start: if ready && self.other.is_none() {
                Choice::Open
            } else {
                Choice::Stop
            },
            asks: false,
        }
    }
}

fn review(
    plan: &Plan,
    mut inspect: impl FnMut() -> Result<Report>,
    approve: impl FnOnce(&Page) -> Result<bool>,
) -> Result<Option<Page>> {
    let first = inspect()?;
    if !approve(&first.page(plan)?)? {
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

pub(super) fn install(plan: &Plan) -> Result<Option<Page>> {
    review(
        plan,
        || Report::measure(plan),
        |page| Ok(dialog::show(page)? == Choice::Go),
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
    let live = local.page(plan)?;
    ensure!(live.details.contains("Visual C++ x64 runtime files found."));
    ensure!(live.note.contains("unsigned") && live.text.contains("Nothing is downloaded"));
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
            |_| {
                asked = true;
                Ok(true)
            },
        );
        let message = result.err().context("Missing file accepted")?.to_string();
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
    ensure!(live.text.contains("is free") && live.details.contains("WebView2"));
    let mut ready = local.clone();
    ready.runtime = Runtime::from_probe(Ok("130.0.1234.56".into()));
    ready.program.free = Some(ready.program.need);
    let page = ready.page(plan)?;
    page.check(&[Choice::Go], Choice::Go)?;
    ensure!(page.details.contains("130.0.1234.56 found") && !page.text.contains("WebView2"));
    // Nobody should need this Setup file again just to open the program.
    let page = ready.completion(plan, true);
    page.check(&[Choice::Open], Choice::Open)?;
    ensure!(page.text.contains("from the Start menu") && page.text.contains("Create a Vault"));
    ensure!(!page.asks && page.details.contains("Open Vault.cmd"));
    let page = ready.completion(plan, false);
    page.check(&[Choice::Open], Choice::Open)?;
    ensure!(page.text.contains(&plan.target.display().to_string()));
    // Free space is rounded down and the need is rounded up.
    for (free, words) in [
        (100 * MIB + MIB - 1, "100 MB is free"),
        (GIB, "1.0 GB is free"),
        (2 * GIB - 1, "1.9 GB is free"),
        (TIB - 1, "1023 GB is free"),
        (TIB + TIB / 2, "1.5 TB is free"),
    ] {
        let space = Space {
            need: 61 * MIB + 1,
            free: Some(free),
        };
        let line = space.line("It", &plan.target)?;
        ensure!(
            line.contains("about 62 MB") && line.contains(words),
            "{line}"
        );
    }
    // The newest other copy with settings gets a mention, by plain name only.
    let base = plan.target.parent().context("Missing local folder")?;
    ensure!(local.other.is_none());
    for name in ["0.46.9", "0.46.10", "0.47", "9.9.9 copy", "1.2.x"] {
        fs::create_dir_all(base.join(format!("Offline Vault {name}/App/State")))?;
    }
    fs::create_dir_all(base.join("Offline Vault 0.99.0/App"))?;
    let mut second = ready.clone();
    second.other = other_version(base);
    ensure!(second.other.as_deref() == Some("Offline Vault 0.46.10"));
    let page = second.page(plan)?;
    page.check(&[Choice::Go], Choice::Go)?;
    ensure!(page.text.contains("Offline Vault 0.46.10 stays on this PC"));
    let page = second.completion(plan, true);
    page.check(&[Choice::Open], Choice::Stop)?;
    ensure!(page.text.contains("START HERE.txt") && !page.text.contains("First time"));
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
    ensure!(unsure.page(plan)?.text.contains("File Explorer"));
    let mut other = ready.clone();
    other.menu = Some(Space {
        need: MIB,
        free: Some(MIB),
    });
    ensure!(other.page(plan)?.details.contains("different drive"));
    for case in [&missing, &unsure] {
        for link in [true, false] {
            let page = case.completion(plan, link);
            page.check(&[], Choice::Stop)?;
            ensure!(page.text.contains("Run Open Vault.cmd") && page.text.contains("WebView2"));
        }
    }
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
            |page| {
                // Enter installs only when there is nothing to think about.
                let start = if warning { Choice::Stop } else { Choice::Go };
                page.check(&[Choice::Go], start)?;
                seen = page.asks
                    && (page.look == Look::Warning) == warning
                    && page.details.contains("Open Vault.cmd")
                    && page.details.contains(&plan.target.display().to_string())
                    && page.details.contains(&plan.shortcut.display().to_string());
                Ok(false)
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
            |_| {
                asked = true;
                Ok(false)
            },
        );
        ensure!(!asked && result.is_err_and(|e| e.to_string().contains("Not enough space")));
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
            |_| Ok(true),
        );
        ensure!(result.is_err_and(|e| e.to_string().contains("No program files were copied")));
    }
    // A window that cannot be shown counts as no answer.
    ensure!(review(plan, || Ok(ready.clone()), |_| bail!("No window")).is_err());
    ensure!(!plan.target.exists() && !plan.shortcut.exists());
    let result = review(
        plan,
        || Ok(missing.clone()),
        |page| Ok(page.text.contains("this PC does not have")),
    )?
    .context("Missing runtime blocked browser installation")?;
    ensure!(
        result.text.contains("Run Open Vault.cmd")
            && plan.shortcut.is_file()
            && plan.target.join("Open Vault.cmd").is_file()
    );
    println!(
        "Setup readiness passed. Local probes, low and unknown space, separate menu, cancellation, changed results and missing runtime fallback checked."
    );
    Ok(())
}

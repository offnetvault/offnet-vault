//! Fresh setup only. No browser environment, runtime installer, registry
//! changes or network lookup. Maintenance does not need a fresh copy's space.
use super::{
    dialog::{Choice, Look, Page},
    settings::{Other, Settings, offered},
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
    others: Vec<Other>,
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
        let others = settings::find(base);
        let settings = offered(&others).iter().map(|o| o.bytes).max();
        // The staged folder is renamed in place. Count the kit once, the
        // 32-byte record, settings that may come along and the upper limit
        // used for the shortcut.
        let program = FILES
            .iter()
            .map(|(_, data, _)| data.len() as u64)
            .sum::<u64>()
            + settings.unwrap_or(0)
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
            others,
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
        let sources = offered(&self.others);
        match (sources, &self.others[..]) {
            ([], []) => {}
            ([], [newer, ..]) => text.push_str(&format!(
                "\n\n{} is also on this PC and is newer. It stays as it is, and this version starts fresh.",
                newer.name
            )),
            ([only], _) => text.push_str(&format!(
                "\n\n{} is also on this PC, with your settings. It stays as it is.",
                only.name
            )),
            _ => text.push_str(
                "\n\nMore than one older version on this PC has settings. Pick the one you want to carry on with. They all stay as they are.",
            ),
        }
        let mut buttons = Vec::new();
        let mut places = String::new();
        for (i, source) in sources.iter().enumerate() {
            buttons.push((
                Choice::Copy(i),
                if sources.len() == 1 {
                    "Install and &copy my settings\nYour library opens as before, with your favorites, queue and added items.".into()
                } else {
                    format!(
                        "Install and copy my settings from {}\n{}",
                        source.name,
                        source.hint()
                    )
                },
            ));
            let state = plan
                .target
                .with_file_name(&source.name)
                .join("App")
                .join("State");
            places.push_str(&format!(
                "\n\nSettings of {}\n{}",
                source.name,
                state.display()
            ));
        }
        buttons.push((
            Choice::Go,
            if sources.is_empty() {
                "&Install"
            } else {
                "&Install without my settings\nThe new version starts fresh."
            }
            .into(),
        ));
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
                "Program folder\n{}\n\nStart menu shortcut\n{}{places}\n\nVisual C++ x64 runtime files found.\n{}\n\nSetup needs no administrator rights, does not change the registry and does not go online. Leave extra space for your library.\n\nTo use your browser instead of the app window, run Open Vault.cmd in the program folder.\n\n{maintenance}",
                plan.target.display(),
                plan.shortcut.display(),
                self.runtime.details()
            ),
            note: UNSIGNED,
            start: if warning { Choice::Stop } else { buttons[0].0 },
            buttons,
            asks: true,
        })
    }

    fn completion(&self, plan: &Plan, link: bool, copied: Option<&str>) -> Page {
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
        text.push_str("\n\n");
        text.push_str(&match (copied, &self.others[..]) {
            (Some(name), _) => {
                format!("Your settings were copied from {name}. That version was not changed.")
            }
            (None, []) => {
                "First time? Choose Create a Vault and pick a new folder for your library.".into()
            }
            (None, [other]) => format!(
                "This version starts fresh. Your settings are still in {}.",
                other.name
            ),
            _ => "This version starts fresh. Your settings are still in the other versions.".into(),
        });
        let ready = problem.is_none();
        let newer = self.others.first().is_some_and(|o| o.newer);
        Page {
            look: Look::Vault,
            title: format!("{NAME} is installed"),
            text,
            details: format!(
                "Program folder\n{folder}\n\nIf the app window does not open, run Open Vault.cmd in that folder to use your browser."
            ),
            note: "",
            buttons: if ready {
                vec![(Choice::Open, "&Open now".into())]
            } else {
                Vec::new()
            },
            start: if ready && !newer {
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
    mut ask: impl FnMut(&Page) -> Result<Choice>,
) -> Result<Option<Page>> {
    let first = inspect()?;
    let mut settings = None;
    match ask(&first.page(plan)?)? {
        Choice::Go => {}
        Choice::Copy(i) => {
            let name = &offered(&first.others)
                .get(i)
                .context("Unknown version")?
                .name;
            let base = plan.target.parent().context("Missing local folder")?;
            settings = Some(loop {
                match Settings::hold(base, name) {
                    Err(e) if removal::in_use(&e) => {
                        let page = removal::close_first(name, "copy your settings", &e);
                        if ask(&page)? != Choice::Go {
                            return Ok(None);
                        }
                    }
                    held => break held.with_context(|| settings::trouble(name))?,
                }
            });
        }
        _ => return Ok(None),
    }
    // No writes before approval. Recheck the fixed locations and the
    // available space just before staging, including separate menu drives.
    let latest = inspect()?;
    latest.space(plan)?;
    let names = |r: &Report| r.others.iter().map(|o| o.name.clone()).collect::<Vec<_>>();
    ensure!(
        first.runtime == latest.runtime
            && names(&first) == names(&latest)
            && first.program.free.is_some() == latest.program.free.is_some()
            && first.menu.as_ref().map(|s| s.free.is_some())
                == latest.menu.as_ref().map(|s| s.free.is_some()),
        "The Windows checks changed during review. Reopen Setup to see the current result. No program files were copied."
    );
    let link = plan.install(settings.as_ref())?;
    let copied = settings.as_ref().map(|s| s.name.as_str());
    Ok(Some(latest.completion(plan, link, copied)))
}

pub(super) fn install(
    plan: &Plan,
    ask: impl FnMut(&Page) -> Result<Choice>,
) -> Result<Option<Page>> {
    review(plan, || Report::measure(plan), ask)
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
                Ok(Choice::Go)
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
    let page = ready.completion(plan, true, None);
    page.check(&[Choice::Open], Choice::Open)?;
    ensure!(page.text.contains("from the Start menu") && page.text.contains("Create a Vault"));
    ensure!(!page.asks && page.details.contains("Open Vault.cmd"));
    let page = ready.completion(plan, false, None);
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
    // Settings in an older version come along when the person wants that, and
    // the space they need is counted. A newer version is only mentioned.
    let base = plan.target.parent().context("Missing local folder")?;
    ensure!(local.others.is_empty());
    let state = base.join("Offline Vault 0.46.10/App/State");
    fs::create_dir_all(&state)?;
    File::create_new(state.join("vault.sqlite"))?.set_len(3 * MIB)?;
    let measured = Report::measure(plan)?;
    ensure!(measured.program.need == local.program.need + 3 * MIB);
    let mut second = ready.clone();
    second.others = measured.others;
    let page = second.page(plan)?;
    page.check(&[Choice::Copy(0), Choice::Go], Choice::Copy(0))?;
    ensure!(
        page.text
            .contains("Offline Vault 0.46.10 is also on this PC")
    );
    ensure!(
        page.details
            .contains(&state.display().to_string().replace('/', "\\"))
    );
    let page = second.completion(plan, true, Some("Offline Vault 0.46.10"));
    page.check(&[Choice::Open], Choice::Open)?;
    ensure!(page.text.contains("copied from Offline Vault 0.46.10."));
    let page = second.completion(plan, true, None);
    page.check(&[Choice::Open], Choice::Open)?;
    ensure!(page.text.contains("still in Offline Vault 0.46.10.") && !page.text.contains("First"));
    // With two of them each has its own button, and the newest comes first.
    let mut third = second.clone();
    let mut another = second.others[0].clone();
    another.name = "Offline Vault 0.46.9".into();
    third.others.push(another);
    let page = third.page(plan)?;
    page.check(
        &[Choice::Copy(0), Choice::Copy(1), Choice::Go],
        Choice::Copy(0),
    )?;
    ensure!(page.text.contains("More than one older version") && page.details.contains("0.46.9"));
    ensure!(page.buttons[1].1.contains("from Offline Vault 0.46.9\n"));
    ensure!(
        third
            .completion(plan, true, None)
            .text
            .contains("the other versions")
    );
    let mut newer = third.clone();
    newer.others[0].newer = true;
    let page = newer.page(plan)?;
    page.check(&[Choice::Go], Choice::Go)?;
    ensure!(page.text.contains("is newer") && !page.details.contains("Settings of"));
    newer
        .completion(plan, true, None)
        .check(&[Choice::Open], Choice::Stop)?;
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
            let page = case.completion(plan, link, None);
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
                Ok(Choice::Stop)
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
                Ok(Choice::Stop)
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
        (&second, &ready),
        (&third, &second),
    ] {
        let mut answers = [before.clone(), after.clone()].into_iter();
        let result = review(
            plan,
            || answers.next().context("Unexpected extra probe"),
            |_| Ok(Choice::Go),
        );
        ensure!(result.is_err_and(|e| e.to_string().contains("No program files were copied")));
    }
    // A window that cannot be shown counts as no answer.
    ensure!(review(plan, || Ok(ready.clone()), |_| bail!("No window")).is_err());
    ensure!(!plan.target.exists() && !plan.shortcut.exists());
    let result = review(
        plan,
        || Ok(missing.clone()),
        |page| {
            ensure!(page.text.contains("this PC does not have"));
            Ok(Choice::Go)
        },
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

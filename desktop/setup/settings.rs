//! Copies a person's settings from an older version that Setup installed.
//! That version has to be closed and is only read. Settings never go into a
//! version that is already installed, so nothing is replaced or merged.
use super::{
    removal::{pin_dir, present},
    *,
};
use std::{
    io::{Read, Seek},
    time::SystemTime,
};

const PROFILES: [&str; 2] = ["State", "PreviewState"];
// One database for each library. The journal is only there when the app was
// stopped halfway through a change, and the database needs it to recover.
const DATABASE: [&str; 2] = ["vault.sqlite", "vault.sqlite-journal"];

#[derive(Clone)]
pub(super) struct Other {
    pub(super) name: String,
    pub(super) newer: bool,
    pub(super) bytes: u64,
    pub(super) library: Option<String>,
    used: Option<SystemTime>,
}

impl Other {
    // What helps a person tell two of their own versions apart.
    pub(super) fn hint(&self) -> String {
        let used = self.used.and_then(|time| time.elapsed().ok());
        let used = used.map(|time| format!("Last used {}.", ago(time.as_secs())));
        let library = self.library.as_ref().map(|dir| format!("Library: {dir}"));
        [used, library]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn ago(seconds: u64) -> String {
    match seconds / 3600 {
        0 => "less than an hour ago".into(),
        1 => "1 hour ago".into(),
        hours @ 2..24 => format!("{hours} hours ago"),
        24..48 => "1 day ago".into(),
        hours => format!("{} days ago", hours / 24),
    }
}

// Only the plain names Setup gives its folders, such as OffNet Vault 0.47.0.
// The app was called Offline Vault up to 0.46.34.
fn number(name: &str) -> Option<[u32; 3]> {
    let version = ["OffNet Vault ", "Offline Vault "]
        .iter()
        .find_map(|title| name.strip_prefix(title))?;
    let parts: Vec<u32> = version.split('.').map_while(|n| n.parse().ok()).collect();
    let [a, b, c] = parts[..] else {
        return None;
    };
    (version == format!("{a}.{b}.{c}")).then_some([a, b, c])
}

// Every file that holds settings, by fixed name below the program folder.
// Locks and anything else in these folders stay behind.
fn files(program: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for profile in PROFILES {
        let state = Path::new("App").join(profile);
        let vaults = state.join("Vaults");
        let mut names = vec![state.join("last-vault.json")];
        names.extend(DATABASE.map(|name| state.join(name)));
        if present(&program.join(&vaults))? {
            for entry in fs::read_dir(program.join(&vaults))? {
                let id = entry?.file_name();
                if id
                    .to_str()
                    .is_some_and(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    names.extend(DATABASE.map(|name| vaults.join(&id).join(name)));
                }
            }
        }
        for name in names {
            if present(&program.join(&name))? {
                found.push(name);
            }
        }
    }
    Ok(found)
}

// The folder of the library that opened last. It is only shown, and the app
// checks this small file itself before it uses it.
fn library(state: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(state.join("last-vault.json"))
        .ok()?
        .take(4096)
        .read_to_string(&mut text)
        .ok()?;
    let entry: serde_json::Value = serde_json::from_str(&text).ok()?;
    let dir = entry["path"].as_str()?;
    (dir.encode_utf16().count() <= 180 && !dir.contains(char::is_control)).then(|| dir.to_owned())
}

// The other versions that have settings, newest first and at most three.
// This only looks, so it also works while one of them is open.
pub(super) fn find(base: &Path) -> Vec<Other> {
    let mut versions: Vec<_> = fs::read_dir(base)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            Some((number(&name)?, name))
        })
        .filter(|(_, name)| name != NAME)
        .collect();
    versions.sort();
    let look = |(version, name): ([u32; 3], String)| {
        let program = base.join(&name);
        let files = files(&program).ok()?;
        let regular = |f: &&PathBuf| f.starts_with("App/State");
        if !files
            .iter()
            .filter(regular)
            .any(|f| f.ends_with(DATABASE[0]))
        {
            return None;
        }
        let info = |f: &PathBuf| fs::symlink_metadata(program.join(f)).ok();
        Some(Other {
            newer: Some(version) > number(NAME),
            bytes: files.iter().filter_map(info).map(|m| m.len()).sum(),
            library: library(&program.join("App/State")),
            used: files
                .iter()
                .filter(regular)
                .filter_map(|f| info(f)?.modified().ok())
                .max(),
            name,
        })
    };
    versions
        .into_iter()
        .rev()
        .filter_map(look)
        .take(3)
        .collect()
}

// Settings can come from older versions. When a newer one is here as well,
// this Setup only mentions it.
pub(super) fn offered(others: &[Other]) -> &[Other] {
    if others.first().is_some_and(|other| other.newer) {
        &[]
    } else {
        others
    }
}

pub(super) fn trouble(name: &str) -> String {
    format!(
        "Setup could not copy your settings from {name}, so nothing was installed.\n\nTo go on without them, open Setup again and choose Install without my settings.\n\nReason"
    )
}

fn digest(mut file: &File) -> Result<[u8; 32]> {
    let mut sha = Sha256::new();
    file.rewind()?;
    std::io::copy(&mut file, &mut sha)?;
    Ok(sha.finalize().into())
}

pub(super) struct Settings {
    pub(super) name: String,
    files: Vec<(PathBuf, File)>,
    _guards: Vec<File>,
}

impl Settings {
    // Windows error 32 here means that version is still open. Afterwards
    // these handles keep it closed and its files as they are.
    pub(super) fn hold(base: &Path, name: &str) -> Result<Self> {
        let program = base.join(name);
        let app = program.join("App");
        let mut guards = vec![pin_dir(&program)?, pin_dir(&app)?];
        for profile in PROFILES {
            let state = app.join(profile);
            if present(&state)? {
                guards.push(pin_dir(&state)?);
                let lock = state.join("instance.lock");
                if present(&lock)? {
                    guards.push(pinned(&lock)?);
                }
            }
        }
        let mut held = Vec::new();
        for file in files(&program)? {
            let path = program.join(&file);
            guards.push(pin_dir(path.parent().context("Missing settings folder")?)?);
            held.push((file, pinned(&path)?));
        }
        ensure!(!held.is_empty(), "Its settings are gone.");
        Ok(Self {
            name: name.to_owned(),
            files: held,
            _guards: guards,
        })
    }

    // Into the new program folder while it is still being prepared.
    pub(super) fn copy(&self, staged: &Path) -> Result<()> {
        let copy = || -> Result<()> {
            for (name, source) in &self.files {
                let path = staged.join(name);
                fs::create_dir_all(path.parent().context("Missing settings folder")?)?;
                let mut target = File::create_new(&path)?;
                let expected = digest(source)?;
                let mut from = source;
                from.rewind()?;
                std::io::copy(&mut from, &mut target)?;
                target.sync_all()?;
                ensure!(
                    digest(&File::open(&path)?)? == expected,
                    "The copy of {} failed verification.",
                    name.display()
                );
            }
            Ok(())
        };
        copy().with_context(|| trouble(&self.name))
    }
}

// Every file below a folder with its contents and the time it last changed.
fn snapshot(dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>> {
    let mut list = Vec::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(dir)?.to_owned();
                list.push((name, fs::read(&path)?, path.metadata()?.modified()?));
            }
        }
    }
    list.sort();
    Ok(list)
}

// The caller gives an empty disposable folder. Everything is made up here.
pub(super) fn self_test(dir: &Path) -> Result<()> {
    use dialog::Choice;
    let base = dir.join("Settings folder");
    let menu = dir.join("Settings menu");
    fs::create_dir(&base)?;
    fs::create_dir(&menu)?;
    let plan = Plan::new(&base, &menu)?;
    let write = |name: String, data: &[u8]| -> Result<()> {
        let path = base.join(name);
        fs::create_dir_all(path.parent().context("Missing sample folder")?)?;
        Ok(fs::write(path, data)?)
    };
    // Names Setup never gives, a version without settings, one that was only
    // used as a preview and one that was opened but never used do not count.
    let (first, second) = ("0a".repeat(32), "f9".repeat(32));
    for name in ["0.47", "0.46.011", "+0.46.12", "0.46.13 copy", "0.46.14.1"] {
        write(
            format!("Offline Vault {name}/App/State/vault.sqlite"),
            b"no",
        )?;
    }
    write("OffNet Vault/App/State/vault.sqlite".into(), b"no")?;
    write("Other Vault 0.46.18/App/State/vault.sqlite".into(), b"no")?;
    write("Offline Vault 0.46.15/App/OfflineVault.exe".into(), b"no")?;
    write(
        "Offline Vault 0.46.17/App/PreviewState/vault.sqlite".into(),
        b"no",
    )?;
    write("Offline Vault 0.46.16/App/State/instance.lock".into(), b"")?;
    ensure!(find(&base).is_empty());
    // The newest comes first, by number and not by its letters. The three
    // newest are enough. Both names of the app count.
    for old in [
        "Offline Vault 0.46.9",
        "OffNet Vault 0.46.8",
        "Offline Vault 0.46.7",
    ] {
        write(
            format!("{old}/App/State/Vaults/{first}/vault.sqlite"),
            b"older",
        )?;
    }
    fs::OpenOptions::new()
        .write(true)
        .open(base.join(format!(
            "Offline Vault 0.46.9/App/State/Vaults/{first}/vault.sqlite"
        )))?
        .set_modified(SystemTime::now() - std::time::Duration::from_secs(74 * 3600))?;
    let name = "Offline Vault 0.46.10";
    let settings = [
        ("App/PreviewState/last-vault.json".into(), "preview place"),
        (
            format!("App/PreviewState/Vaults/{first}/vault.sqlite"),
            "preview",
        ),
        (
            format!("App/State/Vaults/{first}/vault.sqlite"),
            "favorites and queue",
        ),
        (
            format!("App/State/Vaults/{first}/vault.sqlite-journal"),
            "unfinished change",
        ),
        (
            format!("App/State/Vaults/{second}/vault.sqlite"),
            "another library",
        ),
        (
            "App/State/last-vault.json".into(),
            r#"{"path":"D:\\My library","id":"0a","automatic":true}"#,
        ),
        ("App/State/vault.sqlite".into(), "older layout"),
    ];
    for (file, data) in &settings {
        write(format!("{name}/{file}"), data.as_bytes())?;
    }
    for file in [
        "App/OffNetVault.exe".to_owned(),
        "App/PreviewState/instance.lock".to_owned(),
        "App/State/instance.lock".to_owned(),
        "App/State/notes.txt".to_owned(),
        format!("App/State/Vaults/{first}/notes.txt"),
        "App/State/Vaults/check-unfinished/vault.sqlite".to_owned(),
    ] {
        write(format!("{name}/{file}"), b"stays")?;
    }
    let older = base.join(name);
    let before = snapshot(&older)?;
    let found = find(&base);
    ensure!(
        found.iter().map(|o| o.name.as_str()).collect::<Vec<_>>()
            == [name, "Offline Vault 0.46.9", "OffNet Vault 0.46.8"]
            && offered(&found).len() == 3
            && found[0].bytes == settings.iter().map(|(_, d)| d.len() as u64).sum::<u64>()
    );
    ensure!(found[0].hint() == r"Last used less than an hour ago. Library: D:\My library");
    ensure!(found[1].hint() == "Last used 3 days ago.");
    for (hours, words) in [
        (1, "1 hour ago"),
        (23, "23 hours ago"),
        (24, "1 day ago"),
        (48, "2 days ago"),
    ] {
        ensure!(ago(hours * 3600) == words);
    }
    // While Setup copies, that version can't start and nothing can change.
    {
        let held = Settings::hold(&base, name)?;
        for file in [
            "App/State/instance.lock".to_owned(),
            "App/PreviewState/instance.lock".to_owned(),
            settings[2].0.clone(),
        ] {
            let path = older.join(file);
            ensure!(fs::OpenOptions::new().write(true).open(&path).is_err());
            ensure!(fs::read(&path).is_ok() && fs::remove_file(&path).is_err());
        }
        ensure!(fs::rename(&older, base.join("moved")).is_err());
        drop(held);
    }
    let offers = |page: &dialog::Page| {
        let (choices, labels): (Vec<_>, Vec<_>) = page.buttons.iter().cloned().unzip();
        choices[..]
            == [
                Choice::Copy(0),
                Choice::Copy(1),
                Choice::Copy(2),
                Choice::Go,
            ]
            && labels[0].contains(name)
            && labels[1].contains("Offline Vault 0.46.9\nLast used 3 days ago.")
    };
    let untouched = || -> Result<()> {
        ensure!(!plan.target.exists() && fs::read_dir(&menu)?.next().is_none());
        ensure!(fs::read_dir(&base)?.count() == 12 && snapshot(&older)? == before);
        Ok(())
    };
    let mut asked = 0;
    ensure!(
        readiness::install(&plan, |page| {
            asked += 1;
            ensure!(offers(page));
            Ok(Choice::Stop)
        })?
        .is_none()
            && asked == 1
    );
    untouched()?;
    // Still open. Cancel leaves everything alone, also after trying again.
    let app = fs::OpenOptions::new()
        .write(true)
        .open(older.join("App/State/instance.lock"))?;
    asked = 0;
    ensure!(
        readiness::install(&plan, |page| {
            asked += 1;
            if asked == 1 {
                return Ok(Choice::Copy(0));
            }
            page.check(&[Choice::Go], Choice::Go)?;
            ensure!(page.title == format!("Close {name} first") && page.asks);
            Ok(if asked == 2 { Choice::Go } else { Choice::Stop })
        })?
        .is_none()
            && asked == 3
    );
    untouched()?;
    // Something unexpected in place of a database stops before installing.
    let odd = older.join(format!("App/State/Vaults/{}/vault.sqlite", "1".repeat(64)));
    fs::create_dir_all(&odd)?;
    drop(app);
    let error = readiness::install(&plan, |_| Ok(Choice::Copy(0)))
        .err()
        .context("Copied a folder as settings")?;
    ensure!(
        error
            .to_string()
            .contains("choose Install without my settings")
    );
    fs::remove_dir(&odd)?;
    fs::remove_dir(odd.parent().context("Missing sample folder")?)?;
    untouched()?;
    // Closed in time. Only the settings arrive, exactly as they were.
    let mut app = Some(
        fs::OpenOptions::new()
            .write(true)
            .open(older.join(&settings[2].0))?,
    );
    let done = readiness::install(&plan, |page| {
        if offers(page) {
            return Ok(Choice::Copy(0));
        }
        ensure!(app.take().is_some(), "Asked again after closing");
        Ok(Choice::Go)
    })?
    .context("Copying settings was canceled")?;
    ensure!(app.is_none() && done.text.contains(&format!("copied from {name}")));
    ensure!(snapshot(&older)? == before && plan.shortcut.is_file());
    verify(&plan.target)?;
    let mut arrived = Vec::new();
    for profile in PROFILES {
        for (file, data, _) in snapshot(&plan.target.join("App").join(profile))? {
            arrived.push((Path::new("App").join(profile).join(file), data));
        }
    }
    let mut expected: Vec<(PathBuf, Vec<u8>)> = settings
        .iter()
        .map(|(file, data)| (file.split('/').collect(), data.as_bytes().to_vec()))
        .collect();
    arrived.sort();
    expected.sort();
    ensure!(arrived == expected, "Copied {arrived:?}");
    // Never into a version that has settings of its own.
    let own = plan.target.join("App/State/last-vault.json");
    fs::write(&own, b"mine")?;
    ensure!(Settings::hold(&base, name)?.copy(&plan.target).is_err());
    ensure!(fs::read(&own)? == b"mine" && snapshot(&older)? == before);
    // A newer version keeps its settings. They might not fit an older one.
    write(
        format!("Offline Vault 9999.0.0/App/State/Vaults/{first}/vault.sqlite"),
        b"newer",
    )?;
    let found = find(&base);
    ensure!(found[0].newer && found[0].name == "Offline Vault 9999.0.0" && found.len() == 3);
    ensure!(offered(&found).is_empty());
    println!(
        "Settings check passed. Several versions, still open, cancel, exact copies, untouched originals and existing settings checked."
    );
    Ok(())
}

//! Local preferences only. No startup replay and no user strings on the desktop pipe.
use crate::runtime::Shared;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

const KEY: &str = "ui-notificationSettings";
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    finished: bool,
    issues: bool,
    flash: bool,
    banner: bool,
    sound: bool,
    quiet: bool,
    start: u16,
    end: u16,
    until: u64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            finished: true,
            issues: true,
            flash: false,
            banner: false,
            sound: false,
            quiet: false,
            start: 1320,
            end: 480,
            until: 0,
        }
    }
}
impl Preferences {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.start < 1440 && self.end < 1440 && (!self.quiet || self.start != self.end),
            "Choose different start and end times."
        );
        Ok(())
    }
    fn suppressed(&self, now: u64, minute: u16) -> bool {
        now < self.until
            || self.quiet
                && if self.start < self.end {
                    (self.start..self.end).contains(&minute)
                } else {
                    minute >= self.start || minute < self.end
                }
    }
    fn message(
        &self,
        seq: i64,
        verify: bool,
        error: bool,
        now: u64,
        minute: u16,
    ) -> Option<String> {
        let flags =
            u8::from(self.flash) | (u8::from(self.banner) << 1) | (u8::from(self.sound) << 2);
        let enabled = if error { self.issues } else { self.finished };
        if seq <= 0 || flags == 0 || !enabled || self.suppressed(now, minute) {
            return None;
        }
        let kind = if verify { "verify" } else { "download" };
        let result = if error { "error" } else { "done" };
        Some(format!("VAULT_ALERT {seq} {kind} {result} {flags}"))
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[cfg(windows)]
fn local_minute() -> u16 {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut time = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut time);
    }
    time.wHour * 60 + time.wMinute
}
#[cfg(not(windows))]
fn local_minute() -> u16 {
    let seconds = now() as libc::time_t;
    // SAFETY: an all-zero tm is valid, and both pointers live through the call.
    let time = unsafe {
        let mut time: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut time);
        time
    };
    (time.tm_hour * 60 + time.tm_min) as u16
}
fn load(s: &Shared) -> Result<Preferences> {
    let raw = s.db.get(KEY)?;
    let prefs: Preferences = raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    prefs.validate()?;
    Ok(prefs)
}
pub fn snapshot(s: &Shared) -> Value {
    if s.preview || s.temporary {
        return json!(Preferences::default());
    }
    json!(load(s).unwrap_or_default())
}
pub fn change(s: &Shared, input: &Value) -> Result<Value> {
    ensure!(
        !s.preview && !s.temporary,
        "Use the regular app to change alerts."
    );
    let _guard = s.gate.lock().unwrap();
    let mut prefs = load(s).unwrap_or_default();
    match input["op"].as_str() {
        Some("save") => {
            let until = prefs.until;
            prefs = serde_json::from_value(input["value"].clone())
                .context("Review your notification settings.")?;
            prefs.until = until;
            prefs.validate()?;
        }
        Some("snooze") => {
            let minutes = input["minutes"]
                .as_u64()
                .context("Choose a snooze duration.")?;
            ensure!(
                matches!(minutes, 0 | 15 | 60 | 240),
                "Choose 15 minutes, 1 hour or 4 hours."
            );
            prefs.until = if minutes == 0 {
                0
            } else {
                now() + minutes * 60
            };
        }
        _ => anyhow::bail!("Unknown notification setting."),
    }
    s.db.put(KEY, &serde_json::to_string(&prefs)?)?;
    Ok(json!(prefs))
}
pub fn signal(s: &Shared, seq: i64, verify: bool, error: bool) -> Option<String> {
    if s.preview || s.temporary {
        return None;
    }
    load(s)
        .ok()?
        .message(seq, verify, error, now(), local_minute())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_boundaries_and_snooze_expiry() {
        let mut p = Preferences {
            quiet: true,
            ..Default::default()
        };
        for minute in [1320, 1439, 0, 479] {
            assert!(p.suppressed(0, minute))
        }
        for minute in [480, 900, 1319] {
            assert!(!p.suppressed(0, minute))
        }
        p.start = 520;
        p.end = 615;
        assert!(!p.suppressed(0, 519));
        assert!(p.suppressed(0, 520));
        assert!(p.suppressed(0, 614));
        assert!(!p.suppressed(0, 615));
        p.until = 100;
        assert!(p.suppressed(99, 630));
        assert!(!p.suppressed(100, 630));
        assert!(p.suppressed(100, 550));
        p.end = 520;
        assert!(p.validate().is_err());
        p.end = 1440;
        assert!(p.validate().is_err());
    }
    #[test]
    fn desktop_is_opt_in_and_only_receives_fixed_fields() {
        let mut p = Preferences::default();
        assert!(p.message(1, true, false, 0, 0).is_none());
        p.flash = true;
        p.banner = true;
        p.sound = true;
        p.issues = false;
        assert_eq!(
            p.message(2, true, false, 0, 500).as_deref(),
            Some("VAULT_ALERT 2 verify done 7")
        );
        assert!(p.message(2, true, true, 0, 500).is_none());
        p.finished = false;
        p.issues = true;
        p.flash = false;
        p.sound = false;
        assert_eq!(
            p.message(3, false, true, 0, 500).as_deref(),
            Some("VAULT_ALERT 3 download error 2")
        );
        assert!(p.message(4, false, false, 0, 500).is_none());
        p.quiet = true;
        assert!(p.message(5, false, true, 0, 0).is_none());
        p.until = 100;
        assert!(p.message(6, false, true, 0, 500).is_none());
        let mut invalid = json!(p);
        invalid["path"] = json!("bad");
        assert!(serde_json::from_value::<Preferences>(invalid).is_err());
    }
}

//! An explicit, durable plan distinct from drafts and previously running jobs.
use crate::{
    runtime::{Shared, Vault},
    store::Store,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub ids: Vec<String>,
    pub from: u16,
    pub until: u16,
    pub daily: u64,
    #[serde(default)]
    pub paused: bool,
}
impl Plan {
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.from < 1440 && self.until < 1440 && self.from != self.until,
            "Choose distinct start and end times."
        );
        ensure!(
            self.daily == 0 || (100_000_000..=10_000_000_000_000).contains(&self.daily),
            "Daily target must be zero or 0.1–10,000 GB."
        );
        let ids: HashSet<_> = self.ids.iter().collect();
        ensure!(
            !ids.is_empty() && ids.len() == self.ids.len() && ids.len() <= 91,
            "Select distinct original items."
        );
        Ok(())
    }
    pub fn within(&self, minute: u16) -> bool {
        if self.from < self.until {
            minute >= self.from && minute < self.until
        } else {
            minute >= self.from || minute < self.until
        }
    }
}
#[derive(Default)]
pub struct Meter {
    pub day: String,
    pub used: u64,
    last: u64,
    ceiling: u64,
    pub minute: u16,
    checked: Option<Instant>,
}
impl Meter {
    fn refresh(&mut self, db: &Store) -> Result<()> {
        if self
            .checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return Ok(());
        }
        let (day, minute) = db.local_clock()?;
        self.minute = minute;
        if self.day != day {
            let stored = db.get("daily-bytes")?.unwrap_or_else(|| "{}".into());
            let counters: Value = serde_json::from_str(&stored)?;
            self.used = if counters["day"] == day {
                counters["bytes"].as_u64().unwrap_or_default()
            } else {
                0
            };
            self.ceiling = db
                .get("response-limit")?
                .unwrap_or_else(|| "0".into())
                .parse()?;
            self.last = self.used;
            self.day = day;
        }
        self.checked = Some(Instant::now());
        Ok(())
    }
    fn at_limit(&self) -> bool {
        self.ceiling > 0 && self.used >= self.ceiling
    }
    fn record(&mut self, db: &Store, n: u64) -> Result<()> {
        let next = self
            .used
            .checked_add(n)
            .ok_or_else(|| anyhow::anyhow!("Traffic counter overflow"))?;
        // Reserve the next 4 MiB durably before accepting data. An abrupt exit
        // can overcount one reservation but cannot return spent quota.
        if self.ceiling > 0 && next > self.last {
            let reserved = (next.saturating_add(4_194_304)).min(self.ceiling).max(next);
            db.put(
                "daily-bytes",
                &json!({"day":self.day,"bytes":reserved}).to_string(),
            )?;
            self.last = reserved;
        }
        self.used = next;
        if self.ceiling == 0 && self.used.saturating_sub(self.last) >= 4_194_304 {
            self.flush(db)?;
        }
        ensure!(
            self.ceiling == 0 || next <= self.ceiling,
            "Daily response limit reached. Saved bytes kept."
        );
        Ok(())
    }
    fn flush(&mut self, db: &Store) -> Result<()> {
        if self.last != self.used {
            db.put(
                "daily-bytes",
                &json!({"day":self.day,"bytes":self.used}).to_string(),
            )?;
            self.last = self.used;
        }
        Ok(())
    }
}
impl Vault {
    pub fn plan_view(&self) -> Result<Value> {
        let plan = self.plan.lock().unwrap().clone();
        let mut meter = self.meter.lock().unwrap();
        meter.refresh(&self.db)?;
        Ok(
            json!({"plan":plan,"used":meter.used,"ceiling":meter.ceiling,"day":meter.day,"minute":meter.minute,"scheduled":self.scheduled.load(SeqCst)}),
        )
    }
    fn save_plan(&self, plan: Option<Plan>) -> Result<()> {
        self.db.put("schedule", &serde_json::to_string(&plan)?)?;
        *self.plan.lock().unwrap() = plan;
        Ok(())
    }
    pub(crate) fn arm_locked(&self, mut plan: Plan) -> Result<()> {
        ensure!(
            !self.preview && self.online.load(SeqCst) > 0,
            "Allow original downloads in Network settings first."
        );
        ensure!(
            !self.job.lock().unwrap().active,
            "Pause the active job first."
        );
        ensure!(
            self.plan.lock().unwrap().is_none(),
            "Cancel the existing schedule first."
        );
        ensure!(
            !self.diagnosing.load(SeqCst),
            "Wait for the local speed test to finish."
        );
        plan.check()?;
        for id in &plan.ids {
            self.catalog.item(id)?;
        }
        plan.paused = false;
        self.save_plan(Some(plan))?;
        self.db
            .event("Daily download window enabled for the reviewed selection.");
        Ok(())
    }
    pub fn cancel_plan(&self) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        self.save_plan(None)?;
        if self.scheduled.load(SeqCst) {
            self.pause.store(true, SeqCst);
        }
        self.db
            .event("Download schedule cancelled. Saved files were kept.");
        Ok(())
    }
    pub fn suspend_plan(&self) -> Result<()> {
        let p = self.plan.lock().unwrap().clone();
        if let Some(mut p) = p {
            p.paused = true;
            self.save_plan(Some(p))?;
        }
        Ok(())
    }
    pub fn hold(&self) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        self.pause.store(true, SeqCst);
        self.suspend_plan()?;
        // Record the hold before acknowledging it. A crash during worker
        // cleanup must not turn a deliberate pause into an automatic restart.
        let seq = {
            let job = self.job.lock().unwrap();
            if job.active { job.seq } else { 0 }
        };
        if seq > 0 {
            self.db.end(seq, "paused")?;
        }
        self.db.event("Manual pause requested.");
        Ok(())
    }
    pub fn set_ceiling(&self, limit: u64) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        ensure!(
            !self.preview && !self.job.lock().unwrap().active,
            "Pause active work and use the regular app to set the daily limit."
        );
        ensure!(
            limit == 0 || (100_000_000..=10_000_000_000_000).contains(&limit),
            "Choose zero or 0.1 to 10,000 GB."
        );
        let mut meter = self.meter.lock().unwrap();
        meter.refresh(&self.db)?;
        meter.flush(&self.db)?;
        self.db.put("response-limit", &limit.to_string())?;
        meter.ceiling = limit;
        Ok(())
    }
    pub fn at_limit(&self) -> Result<bool> {
        let mut meter = self.meter.lock().unwrap();
        meter.refresh(&self.db)?;
        Ok(meter.at_limit())
    }
    pub fn account(&self, n: usize) -> Result<()> {
        let mut meter = self.meter.lock().unwrap();
        meter.refresh(&self.db)?;
        let outcome = meter.record(&self.db, n as u64);
        let limited = outcome.is_err() && meter.at_limit();
        drop(meter);
        if limited {
            let j = self.job.lock().unwrap();
            if j.active && !j.verify && !j.backup && !j.recovery {
                self.pause.store(true, SeqCst);
            }
        }
        outcome
    }
    pub fn flush_meter(&self) -> Result<()> {
        self.meter.lock().unwrap().flush(&self.db)
    }
    fn eligible(&self, p: &Plan) -> Result<bool> {
        let mut meter = self.meter.lock().unwrap();
        meter.refresh(&self.db)?;
        Ok(!meter.at_limit()
            && !p.paused
            && p.within(meter.minute)
            && (p.daily == 0 || meter.used < p.daily))
    }
    pub fn check_window(&self) -> Result<()> {
        if self.at_limit()? {
            self.pause.store(true, SeqCst);
            anyhow::bail!("Daily response limit reached.");
        }
        if !self.scheduled.load(SeqCst) {
            return Ok(());
        }
        let guard = self.plan.lock().unwrap();
        if let Some(p) = guard.as_ref()
            && self.eligible(p)?
        {
            return Ok(());
        }
        self.pause.store(true, SeqCst);
        anyhow::bail!("Outside the scheduled download window or target reached.")
    }
    pub fn finish_schedule(&self, status: &str) -> Result<()> {
        if self.scheduled.swap(false, SeqCst) {
            match status {
                "complete" => self.save_plan(None)?,
                "error" => self.suspend_plan()?,
                _ => {}
            }
        }
        self.flush_meter()
    }
    fn tick(self: &Shared) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        if self.preview || self.online.load(SeqCst) == 0 || self.job.lock().unwrap().active {
            return Ok(());
        }
        let Some(p) = self.plan.lock().unwrap().clone() else {
            return Ok(());
        };
        if !self.eligible(&p)? {
            return Ok(());
        }
        if let Err(e) = self.start_locked(p.ids, false, true, false) {
            self.suspend_plan()?;
            self.db.event(&format!("Schedule paused. {e}"));
        }
        Ok(())
    }
}
pub async fn run(app: Shared) {
    loop {
        let worker = app.clone();
        let result = tokio::task::spawn_blocking(move || worker.tick()).await;
        if let Ok(Err(e)) = result {
            app.db.event(&format!("Schedule unavailable. {e}"));
            break;
        }
        tokio::time::sleep(Duration::from_secs(8)).await;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_boundaries() {
        let mut p = Plan {
            ids: vec!["books".into()],
            from: 1380,
            until: 120,
            ..Default::default()
        };
        assert!(p.check().is_ok());
        for t in [1380, 1439, 0, 119] {
            assert!(p.within(t));
        }
        for t in [120, 1379] {
            assert!(!p.within(t));
        }
        p.from = 10;
        assert!(p.within(10) && !p.within(9) && !p.within(120));
        p.from = 120;
        assert!(p.check().is_err());
        p.from = 100;
        p.ids.push("books".into());
        assert!(p.check().is_err());
    }
}

//! Separate network parallelism, CPU checks and simultaneous disk reads.
//! A profile is fixed while a job owns the archive. The byte cap remains live.
use crate::{runtime::Vault, store::Store};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub connections: usize,
    pub checks: usize,
    pub readers: usize,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            connections: 3,
            checks: 4,
            readers: 1,
        }
    }
}
impl Profile {
    pub fn lanes(self, cap: u64) -> usize {
        self.connections.min(match cap {
            1..=2_000_000 => 1,
            2_000_001..=6_000_000 => 2,
            _ => 6,
        })
    }
}
pub struct Performance {
    pub profile: Profile,
    pool: Arc<rayon::ThreadPool>,
}
impl Performance {
    pub fn load(db: &Store) -> Result<Self> {
        let p = db
            .get("performance")?
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default();
        Self::new(p)
    }
    pub fn new(profile: Profile) -> Result<Self> {
        ensure!(
            (1..=6).contains(&profile.connections)
                && (1..=8).contains(&profile.checks)
                && (1..=3).contains(&profile.readers),
            "Choose 1–6 connections, 1–8 block workers and 1–3 file readers."
        );
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(profile.checks)
            .thread_name(|n| format!("vault-block-{n}"))
            .build()?;
        Ok(Self {
            profile,
            pool: Arc::new(pool),
        })
    }
}
impl Vault {
    pub fn tuning(&self) -> Profile {
        self.performance.lock().unwrap().profile
    }
    pub fn pool(&self) -> Arc<rayon::ThreadPool> {
        self.performance.lock().unwrap().pool.clone()
    }
    pub fn tune(&self, profile: Profile) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        ensure!(
            !self.job.lock().unwrap().active,
            "Pause or finish the current job before changing workers."
        );
        ensure!(
            !self.diagnosing.load(std::sync::atomic::Ordering::SeqCst),
            "Wait for the local speed test to finish."
        );
        let next = Performance::new(profile)?;
        self.db
            .put("performance", &serde_json::to_string(&profile)?)?;
        *self.performance.lock().unwrap() = next;
        Ok(())
    }
}
#[test]
fn worker_limits() -> Result<()> {
    let mut p = Profile {
        connections: 6,
        checks: 2,
        readers: 3,
    };
    assert_eq!(p.lanes(0), 6);
    assert_eq!(p.lanes(1_500_000), 1);
    assert_eq!(p.lanes(6_000_000), 2);
    assert_eq!(Performance::new(p)?.pool.current_num_threads(), 2);
    p.connections = 1;
    assert_eq!(p.lanes(8_000_000), 1);
    for bad in [
        Profile {
            connections: 7,
            ..p
        },
        Profile { checks: 0, ..p },
        Profile { readers: 4, ..p },
    ] {
        assert!(Performance::new(bad).is_err());
    }
    Ok(())
}

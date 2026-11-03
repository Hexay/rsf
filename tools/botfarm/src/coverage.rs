//! `out/botfarm/coverage.json`: per surface entry, what every run so far exercised (format in
//! docs/design/BOTFARM.md § coverage.json). `count` = accepted calls, what the bots steer by:
//! merged once a window is captured, its replay's verdicts when they land (`land.rs`).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::surface::{CONSOLE, EntryKey, MESSAGE, RPC, Surface};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stat {
    /// Calls vanilla accepted (`ok`).
    pub count: u64,
    pub exercised: u64,
    /// Calls whose replayed action got the same responses from ours.
    #[serde(default)]
    pub verified: u64,
    #[serde(default)]
    pub diverged: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rejects: BTreeMap<String, u64>,
    /// `<run>/s<n>` that first got it accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
}

impl Stat {
    pub fn add(&mut self, o: &Stat) {
        self.count += o.count;
        self.exercised += o.exercised;
        self.verified += o.verified;
        self.diverged += o.diverged;
        for (k, n) in &o.rejects {
            *self.rejects.entry(k.clone()).or_default() += n;
        }
    }
}

/// One scenario's (or run's) stats per entry.
pub type Stats = BTreeMap<EntryKey, Stat>;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Coverage {
    #[serde(default)]
    pub build: u32,
    #[serde(default)]
    pub scenarios: u64,
    #[serde(default)]
    pub rpc: BTreeMap<String, Stat>,
    #[serde(default)]
    pub console: BTreeMap<String, Stat>,
    #[serde(default)]
    pub message: BTreeMap<String, Stat>,
}

impl Coverage {
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display())),
            Err(_) => Ok(Self::default()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, s).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn section(&mut self, s: &str) -> &mut BTreeMap<String, Stat> {
        match s {
            RPC => &mut self.rpc,
            CONSOLE => &mut self.console,
            _ => &mut self.message,
        }
    }

    pub fn get(&self, k: &EntryKey) -> Option<&Stat> {
        match k.0 {
            RPC => self.rpc.get(&k.1),
            CONSOLE => self.console.get(&k.1),
            MESSAGE => self.message.get(&k.1),
            _ => None,
        }
    }

    pub fn accepted(&self, k: &EntryKey) -> bool {
        self.get(k).is_some_and(|s| s.count > 0)
    }

    /// Adds a scenario's stats; returns the entries it got accepted for the first time.
    pub fn merge(&mut self, stats: &Stats, origin: &str) -> Vec<EntryKey> {
        self.scenarios += 1;
        let mut new = Vec::new();
        for (k, s) in stats {
            let e = self.section(k.0).entry(k.1.clone()).or_default();
            if e.count == 0 && s.count > 0 {
                e.first = Some(origin.to_owned());
                new.push(k.clone());
            }
            e.add(s);
        }
        new
    }

    /// Adds the replay's `verified`/`diverged` counts of a scenario [`Self::merge`] already took.
    pub fn add_verdicts(&mut self, stats: &Stats) {
        for (k, s) in stats {
            self.section(k.0).entry(k.1.clone()).or_default().add(s);
        }
    }

    /// Surface entries no run got accepted, by group.
    pub fn gaps<'a>(&self, surface: &'a Surface) -> Vec<(&'a EntryKey, &'a String)> {
        surface
            .entries
            .iter()
            .filter(|(k, _)| !self.accepted(k))
            .collect()
    }
}

/// Totals over surface entries: (entries, exercised, accepted, verified).
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct Totals {
    pub entries: u64,
    pub exercised: u64,
    pub accepted: u64,
    pub verified: u64,
}

impl Totals {
    pub fn add(&mut self, s: Option<&Stat>) {
        self.entries += 1;
        if let Some(s) = s {
            self.exercised += u64::from(s.exercised > 0);
            self.accepted += u64::from(s.count > 0);
            self.verified += u64::from(s.verified > 0);
        }
    }
}

/// Overall, per section and per group (declaring type) totals of `stat` over the surface.
pub fn totals<'a>(
    surface: &Surface,
    stat: impl Fn(&EntryKey) -> Option<&'a Stat>,
) -> (
    Totals,
    BTreeMap<&'static str, Totals>,
    BTreeMap<String, Totals>,
) {
    let (mut all, mut by_section, mut by_group) = (
        Totals::default(),
        BTreeMap::new(),
        BTreeMap::<String, Totals>::new(),
    );
    for (k, group) in &surface.entries {
        let s = stat(k);
        all.add(s);
        by_section.entry(k.0).or_insert_with(Totals::default).add(s);
        by_group.entry(group.clone()).or_default().add(s);
    }
    (all, by_section, by_group)
}

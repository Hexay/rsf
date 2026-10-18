//! Replay results: agreement counts, mismatches by category, state drift.

use std::collections::BTreeMap;
use std::fmt;

use super::trace::Fin;
use crate::state::{AntiHackState, AntiHackType};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Receipt,
    Finalize,
    Terrain,
}

/// Why ours and vanilla's verdicts differ, by the check that disagreed. `Physics` is a query
/// answer the world gave differently (a missing or extra collider, terrain); `Logic` is the port.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Physics(String),
    Logic(&'static str),
}

impl Category {
    pub fn classify(
        ours: Option<AntiHackType>,
        theirs: Option<AntiHackType>,
        collider: &str,
        rewind_differs: bool,
    ) -> Category {
        use AntiHackType::*;
        match (ours, theirs) {
            (_, Some(NoClip)) if ours != Some(NoClip) => {
                if collider.eq_ignore_ascii_case("terrain") {
                    Category::Physics("noclip missed: terrain".into())
                } else {
                    Category::Physics(format!("noclip missed: {}", strip_clone(collider)))
                }
            }
            (Some(NoClip), _) => Category::Physics("noclip extra hit".into()),
            (Some(FlyHack), _) | (_, Some(FlyHack)) if ours != theirs => {
                Category::Physics("flyhack ground probe".into())
            }
            (Some(SpeedHack), _) | (_, Some(SpeedHack)) if ours != theirs => {
                Category::Logic("speedhack")
            }
            _ if rewind_differs => Category::Physics("flyhack rewind clearance".into()),
            _ => Category::Logic("verdict without violation"),
        }
    }
}

fn strip_clone(name: &str) -> &str {
    name.trim_end_matches("(Clone)").trim()
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Category::Physics(s) => write!(f, "physics: {s}"),
            Category::Logic(s) => write!(f, "logic: {s}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Mismatch {
    pub stage: Stage,
    pub frame: u64,
    pub seq: i64,
    pub label: String,
    pub category: Category,
    pub ours: String,
    pub theirs: String,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Finalizes replayed, and those with ticks in them.
    pub frames: usize,
    pub moved: usize,
    pub agree: usize,
    pub receipts: usize,
    pub terrain: usize,
    pub mismatches: Vec<Mismatch>,
    pub kicks_ours: Vec<(u64, String)>,
    pub kicks_vanilla: Vec<(u64, String)>,
    /// Finalizes whose post-state differs from vanilla's beyond 1e-3: in-air, speed distance,
    /// violation level.
    pub drift_air: usize,
    pub drift_speed: usize,
    pub drift_level: usize,
    pub drift_examples: Vec<String>,
    /// Vanilla's finalize verdicts by `change/violation`, for coverage.
    pub verdicts: BTreeMap<String, usize>,
}

impl Report {
    pub fn add(&mut self, m: Mismatch) {
        self.mismatches.push(m);
    }

    pub fn drift(&mut self, st: &AntiHackState, f: &Fin) {
        self.drift_air += usize::from(st.fly.is_in_air != (f.fl[7].0 != 0.0));
        if (st.speed.distance - f.sp[2].0).abs() > 1e-3 {
            self.drift_speed += 1;
            if self.drift_examples.len() < 5 {
                self.drift_examples.push(format!(
                    "f{} speed distance ours {} vanilla {}",
                    f.f, st.speed.distance, f.sp[2].0
                ));
            }
        }
        self.drift_level += usize::from((st.player.violation_level - f.ps[0].0).abs() > 1e-3);
    }

    pub fn count(&self, stage: Stage) -> usize {
        self.mismatches.iter().filter(|m| m.stage == stage).count()
    }

    /// The number the regression test pins: every receipt, finalize and terrain mismatch plus
    /// the kicks that differ.
    pub fn total(&self) -> usize {
        self.mismatches.len() + self.kicks_ours.len().abs_diff(self.kicks_vanilla.len())
    }

    pub fn by_category(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for m in &self.mismatches {
            *out.entry(m.category.to_string()).or_default() += 1;
        }
        out
    }

    pub fn by_label(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for m in &self.mismatches {
            let kind = m.label.split_whitespace().nth(1).unwrap_or("-").to_string();
            *out.entry(kind).or_default() += 1;
        }
        out
    }

    /// First line: the machine-readable summary tools/antihack/hyp.sh parses.
    pub fn summary(&self) -> String {
        let finalize = self.count(Stage::Finalize);
        let pct = if self.frames == 0 {
            100.0
        } else {
            100.0 * self.agree as f64 / self.frames as f64
        };
        format!(
            "{} finalizes ({} moved), {} agree ({pct:.2}%), {} mismatches total; receipts {}/{} agree; terrain {}/{} agree; kicks ours {} vanilla {}",
            self.frames,
            self.moved,
            self.agree,
            self.total(),
            self.receipts - self.count(Stage::Receipt),
            self.receipts,
            self.terrain - self.count(Stage::Terrain),
            self.terrain,
            self.kicks_ours.len(),
            self.kicks_vanilla.len(),
        ) + &format!(" (finalize mismatches {finalize})")
    }
}

//! `when = { … }` on a `[[probe]]`: which calls record (docs/net/PROBES.md § When). Every key
//! given must hold; a key the call cannot tell (no `ent`, no prefab) does not.

use std::collections::HashSet;
use std::sync::OnceLock;

use bevy_ecs::prelude::World;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::V;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// Net ids of `this` (each side its own ids).
    #[serde(default)]
    pub ent: Vec<u64>,
    #[serde(default)]
    pub user: Vec<u64>,
    /// A substring of `this`'s lowercase prefab path.
    pub prefab: Option<String>,
    /// Det frames: from the lockstep start frame when there is one, else the sim's frame.
    pub frames: Option<Range>,
    /// The record's `t`.
    pub t: Option<Range>,
    /// Recorded name (param or watch path) → its record value, as probe.jsonl writes it.
    #[serde(default)]
    pub args: Map<String, Value>,
    #[serde(skip)]
    prefab_ids: OnceLock<HashSet<u32>>,
}

/// `"a-b"` (inclusive) or `"a"`.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(try_from = "String")]
pub struct Range(f64, f64);

impl TryFrom<String> for Range {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        let num = |x: &str| x.trim().parse::<f64>().map_err(|e| format!("when range {s:?}: {e}"));
        match s.split_once('-') {
            Some((a, b)) => Ok(Range(num(a)?, num(b)?)),
            None => num(&s).map(|a| Range(a, a)),
        }
    }
}

impl Range {
    fn holds(self, x: f64) -> bool {
        self.0 <= x && x <= self.1
    }
}

/// When a call happens: its record time and det frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct At {
    pub t: f64,
    pub frame: u64,
    /// The pins' clock (`populate::pinned::clock`, a replay's only); trace records only.
    pub pt: Option<f64>,
    /// Vanilla's `Time.time` of the frame ours handles (`clocks::frames::vanilla_now`); trace only.
    pub vt: Option<f32>,
}

impl At {
    pub fn now(world: &World, epoch0: f64) -> Self {
        let time = world.resource::<crate::sim::SimTime>();
        let start = world.get_resource::<crate::determinism::start::StartFrame>().map_or(0, |s| s.frame);
        let pt = crate::populate::pinned::clock(world);
        let vt = world.contains_resource::<super::trace::Trace>().then(|| crate::clocks::frames::vanilla_now(world)).flatten().map(|v| v as f32);
        At { t: epoch0 + time.now.as_secs_f64(), frame: time.frame.saturating_sub(start), pt, vt }
    }
}

impl When {
    /// Fills the prefab filter's ids from the string pool (once; a no-op without `prefab`).
    pub fn resolve(&self, world: &World) {
        let Some(sub) = &self.prefab else { return };
        let Some(pool) = world.get_resource::<crate::truth::StringPool>() else { return };
        let sub = sub.to_ascii_lowercase();
        self.prefab_ids.get_or_init(|| pool.ids_where(|n| n.contains(&sub)).collect());
    }

    pub fn admits(&self, at: At, ent: Option<u64>, user: Option<u64>, prefab: &mut dyn FnMut() -> Option<u32>, v: &[(&str, V)]) -> bool {
        let listed = |ids: &[u64], x: Option<u64>| ids.is_empty() || x.is_some_and(|x| ids.contains(&x));
        listed(&self.ent, ent)
            && listed(&self.user, user)
            && self.frames.is_none_or(|r| r.holds(at.frame as f64))
            && self.t.is_none_or(|r| r.holds(at.t))
            && self.args.iter().all(|(k, want)| v.iter().any(|(n, x)| n == k && x.json() == *want))
            && (self.prefab.is_none() || prefab().is_some_and(|p| self.prefab_ids.get().is_some_and(|ids| ids.contains(&p))))
    }
}

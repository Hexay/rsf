//! When a recorded clock tick is due on ours' game clock.

use std::collections::{HashMap, VecDeque};

use super::pins::Tick;

/// Ticks fall on vanilla's game clock (`tt`): a window replay's sim runs on it from the start
/// save's `rsf.clock`, so a tick at or before `loaded` is already in the save.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub loaded: f32,
    pub game: f32,
}

impl Tick {
    /// `tt`; a record without one lies before every other.
    pub fn at(&self) -> f32 {
        self.tt.map_or(f32::NEG_INFINITY, f32::from_bits)
    }

    /// `Some(due)`, `None` when the save already holds it.
    fn due(&self, now: Now) -> Option<bool> {
        let at = self.at();
        (at > now.loaded).then_some(at <= now.game)
    }
}

/// The ticks of every key in `m` due by `now`, as (time, key, tick), oldest first (key order
/// breaks ties); ticks the save already holds are dropped.
pub fn due(m: &mut HashMap<String, VecDeque<Tick>>, now: Now) -> Vec<(f32, u64, Tick)> {
    let mut out = Vec::new();
    for (k, q) in m.iter_mut() {
        if q.front().is_none_or(|t| t.due(now) == Some(false)) {
            continue;
        }
        let Ok(key) = k.parse::<u64>() else { continue };
        while let Some(d) = q.front().map(|t| t.due(now)) {
            match d {
                Some(false) => break,
                None => drop(q.pop_front()),
                Some(true) => out.extend(q.pop_front().map(|t| (t.at(), key, t))),
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

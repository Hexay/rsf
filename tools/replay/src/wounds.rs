//! rsf.pins `start_health` / `wounded_before` (rsf_server::combat::pins): what a window's save
//! cannot carry about a player's wounding.

use std::collections::BTreeMap;

use crate::group::{Group, Member};
use crate::plan::{self, DEAD, SLEEPING, WOUNDED};

/// `server.rewounddelay`.
const REWOUND_DELAY: f64 = 60.0;

/// Per userid, each `RespawnAt`'s health in the window.
pub fn start_health(g: &Group) -> BTreeMap<String, Vec<Option<f32>>> {
    let mut out: BTreeMap<String, Vec<Option<f32>>> = BTreeMap::new();
    for m in &g.members {
        let hp = m.start_health.iter().map(|h| h.is_finite().then_some(*h));
        out.entry(m.plan.session.userid.to_string()).or_default().extend(hp);
    }
    out
}

/// Per userid, a pins'-clock time for `lastWoundedStartTime` when vanilla killed the player
/// outright before it was ever wounded or respawned in the window: only a wound within
/// `server.rewounddelay` before the window explains that (`EligibleForWounding`). The time sits
/// just inside the delay at the death, so every earlier hit in the window is refused too, as
/// vanilla's were.
pub fn wounded_before(g: &Group) -> BTreeMap<String, f64> {
    let mut users: BTreeMap<u64, Vec<&Member>> = BTreeMap::new();
    for m in &g.members {
        users.entry(m.plan.session.userid).or_default().push(m);
    }
    users
        .into_iter()
        .filter_map(|(u, ms)| Some((u.to_string(), killed_unwounded(g, &ms)? - REWOUND_DELAY + 0.5)))
        .filter(|(_, at)| *at <= 0.0)
        .collect()
}

/// Pins'-clock seconds of the user's first death in the window (over all its sessions), when no
/// snapshot before it showed it wounded or freshly respawned.
fn killed_unwounded(g: &Group, ms: &[&Member]) -> Option<f64> {
    let mut states: Vec<(f64, i32, i32)> = ms
        .iter()
        .flat_map(|m| {
            let s = plan::own_states(&m.plan, m.life.finish_loading, m.life.end);
            s.into_iter().map(move |(t, _, flags, life)| (m.unix(t) - g.origin(), flags, life))
        })
        .collect();
    states.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut alive = None;
    for (t, flags, life) in states {
        if flags & WOUNDED != 0 || (alive == Some(false) && life != DEAD && flags & SLEEPING != 0) {
            return None;
        }
        if life == DEAD && alive == Some(true) {
            return Some(t);
        }
        alive = Some(life != DEAD);
    }
    None
}

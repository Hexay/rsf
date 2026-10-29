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
    g.members
        .iter()
        .filter(|m| !m.life.dead)
        .filter_map(|m| Some((m.plan.session.userid.to_string(), killed_unwounded(g, m)? - REWOUND_DELAY + 0.5)))
        .filter(|(_, at)| *at <= 0.0)
        .collect()
}

/// Pins'-clock seconds of the member's first death in the window, when no snapshot before it
/// showed it wounded or freshly respawned.
fn killed_unwounded(g: &Group, m: &Member) -> Option<f64> {
    let mut was_dead = false;
    for (t, _, flags, life) in plan::own_states(&m.plan, m.life.finish_loading, m.life.end) {
        if flags & WOUNDED != 0 || (was_dead && life != DEAD && flags & SLEEPING != 0) {
            return None;
        }
        if life == DEAD {
            was_dead = true;
            if t > m.life.finish_loading {
                return Some(m.unix(t) - g.origin());
            }
        }
    }
    None
}

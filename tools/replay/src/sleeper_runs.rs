//! rsf.pins `group_invokes_by_user`, for a sleeper whose pending `UpdateNetworkGroup` ran without
//! changing its group: no GroupChange shows that run (group_invokes.rs reads those that do).
//!
//! `BaseEntity.TryScheduleUpdateNetworkGroup` invokes 5 s ahead and is blocked while one is
//! pending, so a GroupChange at `s` proves a call at `s - 5` that found none pending. Every
//! recording starts with its sleepers falling (`rsf.clearbodies` → `ServerFall` → `MovePosition`),
//! but that fall schedules only when no earlier move (the last session's ticks, its own
//! `StartSleeping` fall) left one pending, and the probes start too late to show it. Both kinds:
//! - gather8-siege-s7 user 1: teleported 4.76 s after the fall, group changed at 12.06. The
//!   teleport was blocked, the turn at 7.05 was not: the fall's invoke was pending until 5.0.
//! - turret-flap-s12 user 1: teleported at 3.89, group changed at 8.89. The teleport scheduled, so
//!   the fall had not (user 0's older invoke ran at 1.63 and changed its group).

use std::collections::HashSet;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::group::{Group, Member};
use crate::group_invokes::{DELAY, DIRECT_WINDOW, direct_cause};
use crate::probes::Rec;

const MOVE: &str = "BasePlayer.MovePosition";
/// A switch this close to an invoke's due time is its run.
const GUARD: f64 = rsf_server::entity::group_pins::GUARD as f64;

/// Adds the proven run of each user whose first session has none yet.
pub fn pin(pins: &mut serde_json::Value, recs: &[Rec], g: &Group, names: &Names) {
    let o = g.origin();
    let mut seen = HashSet::new();
    for m in g.members.iter().filter(|m| seen.insert(m.plan.session.userid) && !m.preconnected) {
        let s = &m.plan.session;
        let Some(run) = s.own_id.and_then(|own| run_of(recs, g, m, own, names)) else { continue };
        let join = m.unix(m.plan.ready) - o;
        let runs = &mut pins["group_invokes_by_user"][s.userid.to_string()];
        let mut all: Vec<[f64; 2]> = serde_json::from_value(runs.clone()).unwrap_or_default();
        if all.first().is_none_or(|r| r[0] > join) {
            all.insert(0, [join, run - o]);
            *runs = serde_json::json!(all);
        }
    }
}

fn run_of(recs: &[Rec], g: &Group, m: &Member, own: u64, names: &Names) -> Option<f64> {
    let (o, all) = (g.origin(), &g.merged.session);
    let mut moves: Vec<f64> = recs.iter().filter(|r| r.ent == Some(own) && r.f == MOVE).map(|r| r.t).collect();
    let fall = moves.iter().copied().rfind(|&t| t < o)?;
    let sent = || all.packets.iter().filter(|p| p.dir == Direction::ServerToClient).map(|p| (all.start + p.t, p)).filter(|&(t, _)| t > o);
    let switch = sent().find(|(_, p)| matches!(p.packet(), Some(Packet::GroupChange(c)) if c.id == own))?.0;
    let caused = |p: &capdiff::session::Pkt| (0.0..DIRECT_WINDOW).contains(&(switch - m.unix(p.t))) && direct_cause(p, names);
    if m.plan.session.packets.iter().any(caused) {
        return None;
    }
    // Vanilla sends a player's EntityPosition right after the call.
    moves.extend(sent().take_while(|&(t, _)| t < switch).filter(|(_, p)| matches!(p.packet(), Some(Packet::EntityPosition(e)) if e.id == own)).map(|(t, _)| t));
    moves.retain(|&t| t > o);
    moves.sort_by(f64::total_cmp);
    pending_run(fall, &moves, switch)
}

/// The run of the invoke `fall` scheduled, when `switch` (the first group change after it) can only
/// come from a call that run let through. `moves`: the later calls, in order.
fn pending_run(fall: f64, moves: &[f64], switch: f64) -> Option<f64> {
    let run = fall + DELAY;
    let plain = moves.first().is_some_and(|&t| reaches(t + DELAY, moves, switch));
    (!plain && reaches(run, moves, switch)).then_some(run)
}

/// Whether the invoke due at `due`, or one that the first move after each run schedules, runs at `switch`.
fn reaches(mut due: f64, moves: &[f64], switch: f64) -> bool {
    while due < switch - GUARD {
        let Some(&next) = moves.iter().find(|&&t| t >= due) else { return false };
        due = next + DELAY;
    }
    due <= switch + GUARD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocked_teleport_shows_the_falls_invoke_pending() {
        assert_eq!(pending_run(0.0, &[4.762, 4.794, 7.053, 7.24, 8.0, 11.37], 12.06), Some(5.0), "gather8-siege-s7 user 1");
        assert_eq!(pending_run(0.0, &[3.802, 3.833, 6.094, 6.28, 9.47, 9.66], 11.097), Some(5.0), "decay-foundation-s24 user 1");
    }

    #[test]
    fn a_teleport_that_scheduled_shows_none_pending() {
        assert_eq!(pending_run(0.0, &[3.887, 3.922], 8.893), None, "turret-flap-s12 user 1");
        assert_eq!(pending_run(0.0, &[3.25, 3.78, 5.16, 8.2], 8.253), None, "metab2-posy-s24 user 0");
        assert_eq!(pending_run(0.0, &[4.19, 4.22, 6.547, 8.495, 9.812, 12.4], 14.816), None, "vehicles4-helispawn-s27 user 1: its second invoke");
    }

    #[test]
    fn a_change_both_explain_or_neither_does_proves_nothing() {
        assert_eq!(pending_run(0.0, &[23.235, 25.81], 28.239), None, "gather8-siege-s7 user 0: idle until long after");
        assert_eq!(pending_run(0.0, &[2.08, 2.11, 8.0], 11.0), None);
    }
}

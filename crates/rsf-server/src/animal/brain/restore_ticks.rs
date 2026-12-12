//! A restored brain's FSM clock before the save, from vanilla's recorded entries and frames:
//! `FSMComponent.Tick` runs at the first frame `maxRefreshIntervalSeconds` after the last tick; a
//! tick transition enters its state inside a tick, an end transition also forces a tick on the
//! next frame. On those ticks each `Trans_NoPlayerConnectionsInRange` on the current chain keeps
//! its own 5 s `timeSinceLastCheck`, which no save holds.

use rsf_ai::animal::Leaf;
use rsf_ai::fsm::{self, Fsm, SLOW_REFRESH, StateId, TransKind};
use rsf_ai::timer::TimeSince;

use super::host::Host;

/// `checkTimeout`.
const CHECK_EVERY: f32 = 5.0;

/// Whether `s` was entered by an end transition: from `prev`'s chain when known, else when only
/// end transitions lead to it.
fn by_end<H: fsm::Host>(fsm: &Fsm<H>, prev: Option<StateId>, s: StateId) -> bool {
    let ends = |a: StateId| fsm.states[a.0 as usize].end.iter().any(|e| e.1 == s);
    match prev {
        Some(p) => fsm.ancestry(p).into_iter().any(ends),
        None => {
            let all = || (0..fsm.states.len()).map(|i| StateId(i as u16));
            all().any(ends) && !all().any(|a| fsm.states[a.0 as usize].transitions.iter().any(|t| t.1 == s))
        }
    }
}

/// Vanilla's ticks from the first entry of `hist` (state, `Time.time`) over `frames`, each with
/// the state current while its transitions were evaluated; and the next tick's time.
pub(super) fn ticks<H: fsm::Host>(fsm: &Fsm<H>, hist: &[(StateId, f64)], frames: &[(f64, f32)]) -> (Vec<(f64, StateId)>, f64) {
    let mut out = Vec::new();
    let Some(&(first, t0)) = hist.first() else { return (out, 0.0) };
    let mut cur = first;
    let mut next = if by_end(fsm, None, first) { t0 } else { t0 + SLOW_REFRESH };
    let mut j = 1;
    for &(t, _) in frames.iter().filter(|f| f.0 > t0) {
        while let Some(&(s, at)) = hist.get(j).filter(|r| r.1 < t) {
            // the entry's own tick evaluated the state it left
            out.push((at, cur));
            next = if by_end(fsm, Some(cur), s) { at } else { at + SLOW_REFRESH };
            cur = s;
            j += 1;
        }
        if t >= next {
            out.push((t, cur));
            next = t + SLOW_REFRESH;
        }
    }
    (out, next)
}

fn within(fsm: &Fsm<Host>, s: StateId, a: StateId) -> bool {
    fsm.ancestry(s).contains(&a)
}

/// The mark's recorded phase (`Tick::fsm`, `Tick::checks`) over the simulated one, when the
/// capture has it.
pub(super) fn apply_mark(fsm: &mut Fsm<Host>, rec: &crate::clocks::pins::Tick) {
    if !apply_mark_clock(fsm, rec) {
        return;
    }
    for (name, bits, val) in &rec.checks {
        let Some(s) = fsm.find(name) else { continue };
        for (tid, _) in fsm.states[s.0 as usize].transitions.clone() {
            // bits = timeSinceLastCheck's stamp as captured (0 = never Init'd: due)
            if let TransKind::Leaf(Leaf::NoPlayerConnectionsInRange(n)) = &mut fsm.trans[tid.0 as usize].kind {
                n.no_players_in_range = *val;
                n.since_last_check = TimeSince(f32::from_bits(*bits));
            }
        }
    }
}

/// The mark's recorded FSM clock (`Tick::fsm`), if the capture has it.
pub(super) fn apply_mark_clock<H: fsm::Host>(fsm: &mut Fsm<H>, rec: &crate::clocks::pins::Tick) -> bool {
    let Some([next, last]) = rec.fsm else { return false };
    fsm.next_refresh = f64::from_bits(next);
    let last = f64::from_bits(last);
    fsm.last_tick = (last >= 0.0).then_some(last);
    true
}

/// Sets each `Trans_NoPlayerConnectionsInRange` on `last`'s chain to its last check before the
/// save. Its phase is known from the entry into its declaring state's subtree; a chain the first
/// record already stood in is left due.
pub(super) fn restore_checks(fsm: &mut Fsm<Host>, hist: &[(StateId, f64)], ticks: &[(f64, StateId)]) {
    let Some(&(last, _)) = hist.last() else { return };
    for a in fsm.ancestry(last) {
        let Some(k) = (0..hist.len()).rev().take_while(|&i| within(fsm, hist[i].0, a)).last() else { continue };
        if k == 0 && hist[0].0 != a {
            continue;
        }
        let from = hist[k].1;
        let mut checked: Option<f32> = None;
        for &(t, _) in ticks.iter().filter(|x| x.0 >= from && within(fsm, x.1, a)) {
            let t = t as f32;
            if checked.is_none_or(|c| t - c >= CHECK_EVERY) {
                checked = Some(t);
            }
        }
        let Some(at) = checked else { continue };
        for (tid, _) in fsm.states[a.0 as usize].transitions.clone() {
            let tr = &mut fsm.trans[tid.0 as usize];
            // still current: every check left the guard false
            let inverted = tr.inverted;
            if let TransKind::Leaf(Leaf::NoPlayerConnectionsInRange(n)) = &mut tr.kind {
                n.no_players_in_range = inverted;
                n.since_last_check.set(at, 0.0);
            }
        }
    }
}

//! One `SendNetworkUpdate` reaches each subscriber when its own `SendEntityUpdates` drains the
//! queue (`BasePlayer.ConnectedPlayersUpdate`), so the capture holds it once per viewer, up to
//! 0.116 s apart (helispawn-s27 #73's horse). When the first delivery became a snapshot step, a
//! later one to a viewer the send has not reached yet is a copy (`vehicle_tracks`).
//! Gotcha: a first delivery dropped as an unchanged pose leaves its copies as steps (as before):
//! held back as sends instead, every entity streamed in to two viewers became one
//! (helispawn-s27: ~800 one-step tracks); dropped, phase-terrainslice-s1 lost a vehicle's sends.

use std::collections::{HashMap, HashSet};

/// The longest gap between one send's first and last delivery.
const LATE_DRAIN: f64 = 0.5;

struct Round {
    t0: f64,
    seen: HashSet<u64>,
    stepped: bool,
}

#[derive(Default)]
pub struct Rounds(HashMap<u64, Round>);

impl Rounds {
    /// The snapshot of `uid` to `conn` at `t`: `true` when it is a copy of a send that became a step.
    pub fn copy(&mut self, uid: u64, t: f64, conn: u64) -> bool {
        if let Some(r) = self.0.get_mut(&uid).filter(|r| t - r.t0 <= LATE_DRAIN && !r.seen.contains(&conn)) {
            r.seen.insert(conn);
            return r.stepped;
        }
        self.0.insert(uid, Round { t0: t, seen: HashSet::from([conn]), stepped: false });
        false
    }

    /// The send first delivered at `t` became a snapshot step.
    pub fn stepped(&mut self, uid: u64, t: f64) {
        if let Some(r) = self.0.get_mut(&uid).filter(|r| r.t0 == t) {
            r.stepped = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Rounds;

    #[test]
    fn copies_of_a_stepped_send() {
        let mut r = Rounds::default();
        assert!(!r.copy(1, 10.0, 183));
        r.stepped(1, 10.0);
        assert!(r.copy(1, 10.03, 389));
        assert!(r.copy(1, 10.116, 735));
        // the first viewer again: the next send
        assert!(!r.copy(1, 10.2, 183));
        // its first delivery was no step: its copies stay
        assert!(!r.copy(1, 10.25, 389));
    }

    #[test]
    fn late_past_the_drain_is_a_new_send() {
        let mut r = Rounds::default();
        assert!(!r.copy(1, 0.0, 1));
        r.stepped(1, 0.0);
        assert!(!r.copy(1, 0.6, 2));
    }
}

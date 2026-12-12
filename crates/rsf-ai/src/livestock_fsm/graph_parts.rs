//! [`super::graph::build`]'s guard helpers and the combat sub-graphs ("Square up", returnToHerd).

use super::kinds::{Kind, Leaf};
use crate::fsm::{Fsm, Host, StateId, TransId, TransKind};

pub(super) struct B<H: Host<State = Kind, Leaf = Leaf>> {
    pub f: Fsm<H>,
}

impl<H: Host<State = Kind, Leaf = Leaf>> B<H> {
    pub fn leaf(&mut self, l: Leaf) -> TransId {
        self.f.guard(TransKind::Leaf(l))
    }
    pub fn slow(&mut self, l: Leaf) -> TransId {
        self.f.guard(TransKind::Slow { leaf: l, cached: false, last: None })
    }
    pub fn not(&mut self, t: TransId) -> TransId {
        self.f.not(t)
    }
    pub fn and(&mut self, a: TransId, b: TransId) -> TransId {
        self.f.and(&[a, b])
    }
    pub fn or(&mut self, a: TransId, b: TransId) -> TransId {
        self.f.or(&[a, b])
    }
    pub fn trigger(&mut self) -> TransId {
        self.f.guard(TransKind::Triggerable { triggered: false, param: None })
    }
    pub fn cooldown(&mut self, c: f32, only_when_started: bool) -> TransId {
        self.f.guard(TransKind::Cooldown { cooldown: c, only_when_started, last: None })
    }
    pub fn elapsed(&mut self, d: f64) -> TransId {
        self.f.guard(TransKind::ElapsedTime { duration: d, start: 0.0 })
    }
    pub fn tir(&mut self, range: f32) -> TransId {
        self.leaf(Leaf::TargetInRange { range, time_to_predict: 0.0, max_height_difference: 0.0 })
    }
    pub fn tif(&mut self, angle: f32) -> TransId {
        self.leaf(Leaf::TargetInFront { angle })
    }
    pub fn reach(&mut self) -> TransId {
        self.slow(Leaf::CanReachTarget)
    }
    /// `TIR { range } & new Trans_CanReachTarget_Slow()`.
    pub fn tir_reach(&mut self, range: f32) -> TransId {
        let a = self.tir(range);
        let b = self.reach();
        self.and(a, b)
    }
    pub fn hurt(&mut self) -> TransId {
        self.leaf(Leaf::RecentlyHurt { threshold: 5.0 })
    }
    pub fn hurt_or(&mut self, herd_mate_hurt: TransId) -> TransId {
        let h = self.hurt();
        self.or(h, herd_mate_hurt)
    }
    pub fn not_following(&mut self) -> TransId {
        let t = self.leaf(Leaf::IsFollowingPlayer);
        self.not(t)
    }
    pub fn not_courting(&mut self) -> TransId {
        let t = self.leaf(Leaf::IsCourting);
        self.not(t)
    }
    pub fn not_near_herd(&mut self) -> TransId {
        let t = self.slow(Leaf::TargetNearHerd { threat_distance: 12.5 });
        self.not(t)
    }
    pub fn and_all(&mut self, parts: &[TransId]) -> TransId {
        let mut t = parts[0];
        for &p in &parts[1..] {
            t = self.and(t, p);
        }
        t
    }
}

/// `returnToHerd`'s edges. `g` = [protective, and4, and5, herdMateHurt, herdThreatened].
pub(super) fn return_to_herd_edges<H: Host<State = Kind, Leaf = Leaf>>(f: &mut B<H>, s: StateId, to: [StateId; 5], g: [TransId; 5]) {
    let [kick, turn_cantering, charge_run, warn_approach, idle] = to;
    let [protective, and4, and5, herd_mate_hurt, herd_threatened] = g;
    let t = f.and(protective, and4);
    f.f.tick_to(s, kick, t);
    let t = f.and(protective, and5);
    f.f.tick_to(s, turn_cantering, t);
    let (o, r, re) = (f.hurt_or(herd_mate_hurt), f.tir(15.0), f.reach());
    let t = f.and_all(&[protective, o, r, re]);
    f.f.tick_to(s, charge_run, t);
    let (r, re) = (f.tir(4.8), f.reach());
    let t = f.and_all(&[protective, herd_threatened, r, re]);
    f.f.tick_to(s, charge_run, t);
    let (cd, re) = (f.cooldown(4.0, false), f.reach());
    let t = f.and_all(&[protective, herd_threatened, cd, re]);
    f.f.tick_to(s, warn_approach, t);
    f.f.fail_to(s, idle, None);
    f.f.end_to(s, idle, None);
}

/// "Square up" and its children. `g` = [and4, and5, kick, turn (the close-range pair),
/// herdMateHurt, herdThreatened].
pub(super) fn square_up_edges<H: Host<State = Kind, Leaf = Leaf>>(f: &mut B<H>, s: StateId, to: [StateId; 9], g: [TransId; 6]) {
    let [idle, warn_approach, warn, charge_run, headbutt, kick, turn_cantering, turn_to_face, observe] = to;
    let [and4, and5, kick_close, turn_close, herd_mate_hurt, herd_threatened] = g;
    let t = f.leaf(Leaf::HasTarget);
    let t = f.not(t);
    f.f.tick_to(s, idle, t);
    let (a, b) = (f.leaf(Leaf::TargetIsInSafeZone), f.leaf(Leaf::IsInSafeZone));
    let t = f.or(a, b);
    f.f.tick_to(s, idle, t);
    let (a, b) = (f.slow(Leaf::IsInWater { min_depth: 1.0 }), f.leaf(Leaf::IsTargetInWater));
    let t = f.or(a, b);
    f.f.tick_to(s, idle, t);

    for st in [warn_approach, warn] {
        f.f.tick_to(st, kick, and4);
        f.f.tick_to(st, turn_cantering, and5);
        let t = f.hurt_or(herd_mate_hurt);
        f.f.tick_to(st, charge_run, t);
        let t = f.tir_reach(4.8);
        f.f.tick_to(st, charge_run, t);
        if st == warn_approach {
            let r = f.tir(10.4);
            let r = f.not(r);
            let nh = f.not_near_herd();
            let t = f.and(r, nh);
            f.f.tick_to(st, observe, t);
            f.f.end_to(st, warn, None);
        } else {
            let (r, re) = (f.tir(10.4), f.reach());
            let t = f.and_all(&[herd_threatened, r, re]);
            f.f.end_to(st, charge_run, Some(t));
            f.f.end_to(st, observe, None);
        }
    }

    let r = f.leaf(Leaf::TargetInRange { range: 4.7, time_to_predict: 0.35, max_height_difference: 1.5 });
    let (tf, sp) = (f.tif(100.0), f.leaf(Leaf::HasStraightPathToTarget { project_target: true }));
    let t = f.and_all(&[r, tf, sp]);
    f.f.tick_to(charge_run, headbutt, t);
    f.f.tick_to(charge_run, kick, kick_close);
    f.f.tick_to(charge_run, turn_cantering, turn_close);
    let t = f.elapsed(6.0);
    f.f.tick_to(charge_run, observe, t);
    f.f.fail_to(charge_run, observe, None);
    f.f.end_to(charge_run, observe, None);

    let r = f.tir(8.0);
    let r = f.not(r);
    f.f.end_to(headbutt, turn_cantering, Some(r));
    let tf = f.tif(60.0);
    let tf = f.not(tf);
    f.f.end_to(headbutt, turn_to_face, Some(tf));
    f.f.fail_to(headbutt, observe, None);
    f.f.end_to(headbutt, observe, None);

    for st in [turn_cantering, turn_to_face] {
        f.f.fail_to(st, observe, None);
        let t = f.tir_reach(4.8);
        f.f.end_to(st, charge_run, Some(t));
        let t = f.tir_reach(10.4);
        f.f.end_to(st, warn_approach, Some(t));
        f.f.end_to(st, observe, None);
    }

    f.f.tick_to(observe, kick, and4);
    f.f.tick_to(observe, turn_cantering, and5);
    let (o, re) = (f.hurt_or(herd_mate_hurt), f.reach());
    let t = f.and(o, re);
    f.f.tick_to(observe, charge_run, t);
    let t = f.tir_reach(4.8);
    f.f.tick_to(observe, charge_run, t);
    let (e, re) = (f.leaf(Leaf::TargetEntersRange { range: 10.4, was_in_range: false }), f.reach());
    let t = f.and(e, re);
    f.f.tick_to(observe, warn_approach, t);
    let (e, re) = (f.elapsed(4.0), f.reach());
    let re = f.not(re);
    let t = f.and(e, re);
    f.f.tick_to(observe, idle, t);
    let (e, r) = (f.elapsed(2.0), f.tir(12.0));
    let r = f.not(r);
    let nh = f.not_near_herd();
    let t = f.and_all(&[e, r, nh]);
    f.f.tick_to(observe, idle, t);
    f.f.fail_to(observe, idle, None);
    f.f.children(s, &[warn_approach, warn, charge_run, headbutt, turn_cantering, turn_to_face, observe]);
}

//! `LivestockAnimalFSM.InitShared`: the cow/bull/calf graph. Shared guard instances (the
//! component's `*Transition` fields, the `trans_And*` locals) are one [`TransId`] each, as in
//! vanilla; `a & b & c` nests left (`Trans_And { Trans_And { a, b }, c }`).

pub use super::kinds::{Kind, Leaf};

use super::consume::ConsumeSearch;
use super::routine::{AfterFailedFoodSearch, WantsBedtimeRest, WantsRest, WantsSleep};
use super::trans::Sort;
use crate::fsm::mount::{DebugMove, Mounting};
use crate::fsm::{Fsm, Host, StateId, TransId, TransKind};

/// The states and triggers the component's overrides compare against or fire.
#[derive(Debug, Clone, Copy)]
pub struct Handles {
    pub wait: StateId,
    pub random_idle: StateId,
    pub roam: StateId,
    pub graze: StateId,
    pub rest: StateId,
    pub food_search: StateId,
    pub seek_mate: StateId,
    pub await_mate: StateId,
    pub frolic: StateId,
    pub mate: StateId,
    pub newborn: StateId,
    pub pregnant: StateId,
    pub hurt: StateId,
    pub turn_and_run: StateId,
    pub get_up: StateId,
    pub raise_head: StateId,
    pub dead: StateId,
    pub mount_vehicle: StateId,
    pub death_trans: TransId,
    pub hurt_trans: TransId,
    pub turn_and_run_trans: TransId,
    pub mounting: Mounting,
    pub debug: DebugMove,
}

// TODO(exact): names are the classes' defaults; prefabs may serialize their own `_Name`
const STATES: [(Kind, &str); 39] = [
    (Kind::RandomIdle, "PlayRandomAnimation"),
    (Kind::Roam, "LivestockRoam"),
    (Kind::FriskyCanter, "FriskyCanter"),
    (Kind::Follow, "Follow"),
    (Kind::TurnToLeader, "TurnToLeader"),
    (Kind::CuriousFollow, "CuriousFollow"),
    (Kind::Patrol, "Patrol_Points"),
    (Kind::Graze, "Graze"),
    (Kind::Drink, "Drink"),
    (Kind::Flee, "HerdFlee"),
    (Kind::Sleep, "Sleep"),
    (Kind::Rest, "Rest"),
    (Kind::FoodSearch, "PlayAnimation"),
    (Kind::SeekMate, "SeekMate"),
    (Kind::AwaitMate, "AwaitMate"),
    (Kind::Frolic, "Frolic"),
    (Kind::Mate, "Mate"),
    (Kind::Pregnant, "Pregnant"),
    (Kind::Newborn, "Newborn"),
    (Kind::StayNearMother, "StayNearMother"),
    (Kind::Hurt, "LivestockHurt"),
    (Kind::TurnAndRun, "TurnAndRun"),
    (Kind::GetUp, "GetUp"),
    (Kind::RaiseHead, "RaiseHead"),
    (Kind::WarnApproach, "SquareUpApproach"),
    (Kind::Warn, "Stomp"),
    (Kind::ChargeRun, "MoveToTarget"),
    (Kind::Headbutt, "AttackWithTracking"),
    (Kind::Kick, "ShovingAttack"),
    (Kind::KickBehind, "ShovingAttack"),
    (Kind::TurnToFace, "TurnToTarget"),
    (Kind::TurnCantering, "TurnToTarget"),
    (Kind::Observe, "HoldGround"),
    (Kind::ReturnToHerd, "ReturnToHerd"),
    (Kind::Dead, "Dead"),
    (Kind::MountVehicle, "MountVehicle"),
    (Kind::Mounted, "Mounted"),
    (Kind::DismountVehicle, "DismountVehicle"),
    (Kind::DebugMoveTo, "DebugMoveTo"),
];

struct B<H: Host<State = Kind, Leaf = Leaf>> {
    f: Fsm<H>,
}

impl<H: Host<State = Kind, Leaf = Leaf>> B<H> {
    fn leaf(&mut self, l: Leaf) -> TransId {
        self.f.guard(TransKind::Leaf(l))
    }
    fn slow(&mut self, l: Leaf) -> TransId {
        self.f.guard(TransKind::Slow { leaf: l, cached: false, last: None })
    }
    fn not(&mut self, t: TransId) -> TransId {
        self.f.not(t)
    }
    fn and(&mut self, a: TransId, b: TransId) -> TransId {
        self.f.and(&[a, b])
    }
    fn or(&mut self, a: TransId, b: TransId) -> TransId {
        self.f.or(&[a, b])
    }
    fn trigger(&mut self) -> TransId {
        self.f.guard(TransKind::Triggerable { triggered: false, param: None })
    }
    fn cooldown(&mut self, c: f32, only_when_started: bool) -> TransId {
        self.f.guard(TransKind::Cooldown { cooldown: c, only_when_started, last: None })
    }
    fn elapsed(&mut self, d: f64) -> TransId {
        self.f.guard(TransKind::ElapsedTime { duration: d, start: 0.0 })
    }
    fn tir(&mut self, range: f32) -> TransId {
        self.leaf(Leaf::TargetInRange { range, time_to_predict: 0.0, max_height_difference: 0.0 })
    }
    fn tif(&mut self, angle: f32) -> TransId {
        self.leaf(Leaf::TargetInFront { angle })
    }
    fn reach(&mut self) -> TransId {
        self.slow(Leaf::CanReachTarget)
    }
    /// `TIR { range } & new Trans_CanReachTarget_Slow()`.
    fn tir_reach(&mut self, range: f32) -> TransId {
        let a = self.tir(range);
        let b = self.reach();
        self.and(a, b)
    }
    fn hurt(&mut self) -> TransId {
        self.leaf(Leaf::RecentlyHurt { threshold: 5.0 })
    }
    fn hurt_or(&mut self, herd_mate_hurt: TransId) -> TransId {
        let h = self.hurt();
        self.or(h, herd_mate_hurt)
    }
    fn not_following(&mut self) -> TransId {
        let t = self.leaf(Leaf::IsFollowingPlayer);
        self.not(t)
    }
    fn not_courting(&mut self) -> TransId {
        let t = self.leaf(Leaf::IsCourting);
        self.not(t)
    }
    fn not_near_herd(&mut self) -> TransId {
        let t = self.slow(Leaf::TargetNearHerd { threat_distance: 12.5 });
        self.not(t)
    }
    fn and_all(&mut self, parts: &[TransId]) -> TransId {
        let mut t = parts[0];
        for &p in &parts[1..] {
            t = self.and(t, p);
        }
        t
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.InitShared
/// The server branch after `base.InitShared()`; the caller sets [`super::Mind::new`], then
/// `set_state(handles.wait)` and `set_active(true)`.
pub fn build<H: Host<State = Kind, Leaf = Leaf>>(patrol_enabled: bool) -> (Fsm<H>, Handles) {
    let mut b = B::<H> { f: Fsm::default() };
    let s: Vec<StateId> = STATES.iter().map(|&(k, n)| b.f.state(n, k)).collect();
    let [idle, roam, frisky, follow, turn_to_leader, curious, patrol, graze, drink, flee, sleep, rest, food_search, seek_mate, await_mate, frolic, mate, pregnant, newborn, stay_near_mother, hurt, turn_and_run, get_up, raise_head, warn_approach, warn, charge_run, headbutt, kick, kick_behind, turn_to_face, turn_cantering, observe, return_to_herd, dead, mount_vehicle, mounted, dismount_vehicle, debug_move]: [StateId; 39] =
        s.try_into().unwrap_or_else(|_| unreachable!());

    let food_roam = b.leaf(Leaf::AfterFailedFoodSearch(AfterFailedFoodSearch::looks_elsewhere()));
    let very_happy = b.leaf(Leaf::IsVeryHappy { chance: 0.15 });
    let curious_t = b.leaf(Leaf::IsCuriousAboutPlayer);
    let graze_t = b.leaf(Leaf::ConsumeLocationInRange(ConsumeSearch::graze()));
    let drink_t = b.leaf(Leaf::ConsumeLocationInRange(ConsumeSearch::drink()));
    let food_search_failed = b.leaf(Leaf::AfterFailedFoodSearch(AfterFailedFoodSearch::failed()));
    let bedtime_rest = b.leaf(Leaf::WantsBedtimeRest(WantsBedtimeRest::default()));
    let rest_t = b.leaf(Leaf::WantsRest(WantsRest::default()));
    let newborn_t = b.leaf(Leaf::IsNewborn);
    let can_breed = b.slow(Leaf::CanBreed { retry_delay: 15.0 });
    let mate_request = b.leaf(Leaf::HasMateRequest);
    let suitor_frolicking = b.leaf(Leaf::SuitorIsFrolicking);
    let male = b.leaf(Leaf::IsMale);
    let strayed_mother = b.leaf(Leaf::StrayedFromMother { stray_distance: 15.0 });
    let lying_down = b.leaf(Leaf::IsLyingDown);
    let protective = b.leaf(Leaf::HasThreatTarget { target_protected_by_mount: false, sort: Sort::Protective });
    let herd_threatened = b.slow(Leaf::TargetNearHerd { threat_distance: 10.0 });
    let would_run = b.slow(Leaf::WouldRunFromAHit { bull_stands_ground_above: 0.8 });
    let herd_mate_hurt = b.leaf(Leaf::HerdMateHurt);
    let strayed_herd = b.slow(Leaf::StrayedFromHerd { stray_distance: 20.0 });

    let root = b.f.state("Root", Kind::Nothing);
    let alive = b.f.state("Alive", Kind::Nothing);
    let wait = b.f.state("WaitForNavMesh", Kind::Nothing);
    let can_flee = b.f.state("Can flee", Kind::Nothing);
    let can_follow = b.f.state("Can follow", Kind::Nothing);
    let not_hurt = b.f.state("Not hurt", Kind::Nothing);
    let square_up = b.f.state("Square up", Kind::Nothing);
    let not_engaged = b.f.state("Not engaged", Kind::Nothing);

    let cooldown3 = b.cooldown(3.0, true);
    let (r, tf) = (b.tir(3.0), b.tif(150.0));
    let tf = b.not(tf);
    let and1 = b.and(r, tf);
    let r = b.leaf(Leaf::TargetInRange { range: 3.0, time_to_predict: 0.0, max_height_difference: 1.5 });
    let tf = b.tif(100.0);
    let tf = b.not(tf);
    let and2 = b.and(r, tf);
    let reach = b.reach();
    let straight = b.leaf(Leaf::HasStraightPathToTarget { project_target: true });
    let and3 = b.and(reach, straight);
    let k = b.leaf(Leaf::HasKick);
    let and4 = b.and_all(&[and1, k, cooldown3, and3]);
    let k = b.leaf(Leaf::HasKick);
    let kick_close = b.and_all(&[and2, k, cooldown3, and3]);
    let (k, ct) = (b.leaf(Leaf::HasKick), b.leaf(Leaf::HasCanterTurn));
    let k = b.not(k);
    let and5 = b.and_all(&[and1, k, ct, and3]);
    let (k, ct) = (b.leaf(Leaf::HasKick), b.leaf(Leaf::HasCanterTurn));
    let k = b.not(k);
    let turn_close = b.and_all(&[and2, k, ct, and3]);
    let (c, cd) = (b.leaf(Leaf::ChasedFromBehind { range: 4.0, rear_angle: 100.0 }), b.cooldown(3.0, false));
    let chased = b.and_all(&[c, cd, and3]);
    let (h, n, a) = (b.hurt(), b.leaf(Leaf::LoudNoiseNearby { range: 0.0 }), b.leaf(Leaf::AggressorNearby));
    let ho = b.or(h, n);
    let ho = b.or(ho, a);
    let pt = b.and(protective, herd_threatened);
    let startled = b.or(ho, pt);
    let death = b.trigger();
    let hurt_trans = b.trigger();
    let turn_and_run_trans = b.trigger();

    let f = &mut b;
    f.f.tick_to(alive, dead, death);
    f.f.children(root, &[alive, dead]);
    if patrol_enabled {
        let t = f.leaf(Leaf::IsNavmeshReady);
        f.f.tick_to(wait, patrol, t);
        f.f.children(alive, &[wait, patrol]);
    } else {
        let t = f.and(lying_down, startled);
        f.f.tick_to(not_hurt, get_up, t);
        f.f.tick_to(not_hurt, hurt, hurt_trans);
        f.f.tick_to(not_hurt, turn_and_run, turn_and_run_trans);
        let t = f.leaf(Leaf::LeaderBehind);
        f.f.tick_to(not_hurt, turn_to_leader, t);

        f.f.tick_to(wait, newborn, newborn_t);
        let t = f.leaf(Leaf::IsNavmeshReady);
        f.f.tick_to(wait, idle, t);

        let t = f.leaf(Leaf::LeadOutranksTarget);
        f.f.tick_to(can_flee, follow, t);
        let (h, n, a) = (f.hurt(), f.leaf(Leaf::LoudNoiseNearby { range: 0.0 }), f.leaf(Leaf::AggressorNearby));
        let o = f.or(h, n);
        let o = f.or(o, a);
        let (nf, cd) = (f.not_following(), f.cooldown(5.0, false));
        let t = f.and_all(&[o, would_run, nf, cd]);
        f.f.tick_to(can_flee, flee, t);
        let p = f.leaf(Leaf::HasThreatTarget { target_protected_by_mount: true, sort: Sort::Protective });
        let r = f.tir(10.4);
        let o = f.or(r, herd_threatened);
        let t = f.and(p, o);
        f.f.tick_to(can_flee, flee, t);

        let t = f.and(protective, and4);
        f.f.tick_to(not_engaged, kick, t);
        let t = f.and(protective, and5);
        f.f.tick_to(not_engaged, turn_cantering, t);
        f.f.tick_to(not_engaged, kick_behind, chased);
        let o = f.hurt_or(herd_mate_hurt);
        let n = f.leaf(Leaf::LoudNoiseNearby { range: 20.0 });
        let o = f.or(o, n);
        let r = f.reach();
        let t = f.and_all(&[protective, o, r]);
        f.f.tick_to(not_engaged, charge_run, t);
        let (nc, r) = (f.not_courting(), f.tir(4.8));
        let tf = f.tif(150.0);
        let o = f.or(tf, herd_threatened);
        let re = f.reach();
        let t = f.and_all(&[protective, nc, r, o, re]);
        f.f.tick_to(not_engaged, charge_run, t);
        let (nc, r, tf) = (f.not_courting(), f.tir(10.4), f.tif(150.0));
        let rf = f.and(r, tf);
        let o = f.or(rf, herd_threatened);
        let (cd, re) = (f.cooldown(4.0, false), f.reach());
        let t = f.and_all(&[protective, nc, o, cd, re]);
        f.f.tick_to(not_engaged, warn_approach, t);

        f.f.tick_to(can_follow, newborn, newborn_t);
        let t = f.leaf(Leaf::IsFollowingPlayer);
        f.f.tick_to(can_follow, follow, t);
        f.f.tick_to(can_follow, stay_near_mother, strayed_mother);
        let t = f.leaf(Leaf::IsPregnant);
        f.f.tick_to(can_follow, pregnant, t);
        f.f.tick_to(can_follow, seek_mate, can_breed);
        f.f.tick_to(can_follow, await_mate, mate_request);
        f.f.tick_to(can_follow, curious, curious_t);
        f.f.tick_to(can_follow, return_to_herd, strayed_herd);

        f.f.tick_to(idle, graze, graze_t);
        f.f.end_to(idle, rest, Some(bedtime_rest));
        let t = f.leaf(Leaf::WantsSleep(WantsSleep::default()));
        f.f.end_to(idle, sleep, Some(t));
        f.f.end_to(idle, drink, Some(drink_t));
        f.f.end_to(idle, graze, Some(graze_t));
        f.f.end_to(idle, frisky, Some(very_happy));
        f.f.end_to(idle, food_search, Some(food_search_failed));
        f.f.end_to(idle, roam, Some(food_roam));
        f.f.end_to(idle, rest, Some(rest_t));
        f.f.end_to(idle, idle, None);
        f.f.end_to(graze, idle, None);
        f.f.end_to(drink, idle, None);
        let t = f.leaf(Leaf::Stranded);
        f.f.fail_to(roam, dead, Some(t));
        f.f.end_to(roam, idle, None);
        for st in [frisky, rest, food_search, sleep] {
            f.f.end_to(st, idle, None);
        }
        f.f.children(can_follow, &[idle, graze, drink, roam, frisky, rest, food_search, sleep]);

        let t = f.not_following();
        f.f.tick_to(follow, idle, t);
        let t = f.leaf(Leaf::StillCuriousAboutPlayer);
        let t = f.not(t);
        f.f.tick_to(curious, idle, t);
        f.f.fail_to(curious, idle, None);
        f.f.end_to(stay_near_mother, idle, None);
        f.f.end_to(newborn, idle, None);
        f.f.fail_to(seek_mate, idle, None);
        f.f.end_to(seek_mate, frolic, None);
        f.f.tick_to(await_mate, frolic, suitor_frolicking);
        f.f.end_to(await_mate, idle, None);
        f.f.end_to(frolic, mate, Some(male));
        f.f.end_to(frolic, idle, None);
        f.f.fail_to(mate, idle, None);
        f.f.end_to(mate, idle, None);
        f.f.end_to(pregnant, idle, None);
        f.f.children(not_engaged, &[can_follow, follow, curious, stay_near_mother, newborn, seek_mate, await_mate, frolic, mate, pregnant]);

        return_to_herd_edges(f, return_to_herd, [kick, turn_cantering, charge_run, warn_approach, idle], [protective, and4, and5, herd_mate_hurt, herd_threatened]);
        square_up_edges(f, square_up, [idle, warn_approach, warn, charge_run, headbutt, kick, turn_cantering, turn_to_face, observe], [and4, and5, kick_close, turn_close, herd_mate_hurt, herd_threatened]);
        f.f.children(can_flee, &[not_engaged, return_to_herd, square_up]);

        let t = f.leaf(Leaf::HasTarget);
        let t = f.not(t);
        f.f.tick_to(kick, idle, t);
        f.f.fail_to(kick, observe, None);
        f.f.end_to(kick, turn_to_face, None);
        f.f.end_to(kick_behind, flee, None);
        f.f.tick_to(flee, kick_behind, chased);
        let (o, r) = (f.hurt_or(herd_mate_hurt), f.reach());
        let t = f.and_all(&[protective, o, r]);
        f.f.tick_to(flee, charge_run, t);
        let p = f.leaf(Leaf::HasThreatTarget { target_protected_by_mount: false, sort: Sort::Protective });
        let (r, re) = (f.tir(8.0), f.reach());
        let t = f.and_all(&[p, r, re]);
        f.f.end_to(flee, charge_run, Some(t));
        f.f.end_to(flee, idle, None);
        let nf = f.not_following();
        let t = f.and_all(&[startled, would_run, nf]);
        f.f.end_to(raise_head, flee, Some(t));
        f.f.end_to(raise_head, idle, None);
        f.f.children(not_hurt, &[wait, can_flee, kick, kick_behind, flee, raise_head]);

        f.f.end_to(hurt, flee, Some(would_run));
        f.f.end_to(hurt, idle, None);
        f.f.end_to(turn_and_run, flee, None);
        let t = f.not_following();
        f.f.tick_to(turn_to_leader, idle, t);
        f.f.end_to(turn_to_leader, follow, None);
        let nf = f.not_following();
        let t = f.and_all(&[startled, would_run, nf]);
        f.f.end_to(get_up, flee, Some(t));
        f.f.end_to(get_up, idle, None);
        f.f.children(alive, &[not_hurt, hurt, turn_and_run, turn_to_leader, get_up]);
    }
    let debug = b.f.register_debug_move_to(alive, debug_move);
    let mounting = b.f.register_mounting(alive, idle, (mount_vehicle, mounted, dismount_vehicle));
    let h = Handles {
        wait,
        random_idle: idle,
        roam,
        graze,
        rest,
        food_search,
        seek_mate,
        await_mate,
        frolic,
        mate,
        newborn,
        pregnant,
        hurt,
        turn_and_run,
        get_up,
        raise_head,
        dead,
        mount_vehicle,
        death_trans: death,
        hurt_trans,
        turn_and_run_trans,
        mounting,
        debug,
    };
    (b.f, h)
}

/// `returnToHerd`'s edges. `g` = [protective, and4, and5, herdMateHurt, herdThreatened].
fn return_to_herd_edges<H: Host<State = Kind, Leaf = Leaf>>(f: &mut B<H>, s: StateId, to: [StateId; 5], g: [TransId; 5]) {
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
fn square_up_edges<H: Host<State = Kind, Leaf = Leaf>>(f: &mut B<H>, s: StateId, to: [StateId; 9], g: [TransId; 6]) {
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

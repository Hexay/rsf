//! `CrocodileFSM.InitShared`: per state, transitions in vanilla's add order (evaluation order).
//! Its `approach` and `hurt` fields never join the graph (`hurt` only lends `Hurt` its additive).

use std::collections::HashMap;

use super::{B, Kind, Leaf, in_range};
use crate::fsm::mount::DebugMove;
use crate::fsm::{Fsm, Host, StateId, TransId};

/// `CrocodileFSM`'s public state fields and their classes, in declaration order.
pub const STATES: [(&str, &str); 16] = [
    ("randomIdle", "State_PlayRandomAnimation"),
    ("roam", "State_Roam"),
    ("approach", "State_CircleDynamic"),
    ("charge", "State_CrocCharge"),
    ("intimidate", "State_CrocIntimidate"),
    ("intimidateTurn", "State_CrocTurn"),
    ("staticAttack", "State_AttackWithTracking"),
    ("bellyFlop", "State_AttackWithTracking"),
    ("intimidateSnap", "State_AttackWithTracking"),
    ("swimAttack", "State_AttackWithTracking"),
    ("flee", "State_GoBackToWater"),
    ("hurt", "State_HurtWithAdditive"),
    ("dead", "State_Dead"),
    ("approachFood", "State_ApproachFood"),
    ("bringFoodBackToWater", "State_BringFoodBackToWater"),
    ("diveRoam", "State_TryAmbushUnderwater"),
];

/// The croc prefab's public states' serialized `_Name`s (field → name; absent = the class default).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CrocParams {
    pub names: HashMap<String, String>,
    /// `hurt.WeakHitAdditive`, the clip's name.
    pub weak_hit_additive: Option<String>,
}

impl CrocParams {
    /// `FSMStateBase.Name` of public state `field`.
    pub fn name(&self, field: &str) -> String {
        super::field_state_name(&self.names, &STATES, field)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CrocHandles {
    pub death: TransId,
    pub hurt: TransId,
    pub encounter_end: TransId,
    pub approach_food: StateId,
    pub bring_food: StateId,
    pub intimidate: StateId,
    pub dead: StateId,
    pub wait: StateId,
    pub debug: DebugMove,
}

/// port: Rust.Ai.Gen2.CrocodileFSM.InitShared
/// Builds the graph; [`super::start`] at `handles.wait` then runs it.
pub fn build<H: Host<State = Kind, Leaf = Leaf>>(p: &CrocParams) -> (Fsm<H>, CrocHandles) {
    let mut f = Fsm::<H>::default();
    let mut b = B(&mut f);
    let random_idle = b.named(&p.name("randomIdle"), Kind::PlayRandomAnimation);
    let roam = b.named(&p.name("roam"), Kind::Roam);
    let charge = b.named(&p.name("charge"), Kind::CrocCharge);
    let intimidate = b.named(&p.name("intimidate"), Kind::CrocIntimidate);
    let intimidate_turn = b.named(&p.name("intimidateTurn"), Kind::CrocTurn);
    let static_attack = b.named(&p.name("staticAttack"), Kind::AttackWithTracking);
    let belly_flop = b.named(&p.name("bellyFlop"), Kind::AttackWithTracking);
    let intimidate_snap = b.named(&p.name("intimidateSnap"), Kind::AttackWithTracking);
    let swim_attack = b.named(&p.name("swimAttack"), Kind::AttackWithTracking);
    let flee = b.named(&p.name("flee"), Kind::GoBackToWater);
    let dead = b.named(&p.name("dead"), Kind::Dead);
    let approach_food = b.named(&p.name("approachFood"), Kind::ApproachFood);
    let bring_food = b.named(&p.name("bringFoodBackToWater"), Kind::BringFoodBackToWater);
    let dive_roam = b.named(&p.name("diveRoam"), Kind::TryAmbushUnderwater);

    let wait = b.named("WaitForNavMesh", Kind::Nothing);
    let to_foundation = b.named("MoveToFoundation", Kind::MoveToBreakFoundation);
    let break_foundation = b.named("BreakFoundation", Kind::CrocBreakFoundation);
    let death = b.triggerable();
    let hurt_t = b.triggerable();
    let encounter_end = b.triggerable();
    let swimming = b.leaf(Leaf::IsSwimming);
    let not_swimming = b.not_leaf(Leaf::IsSwimming);
    let r30 = b.leaf(in_range(30.0));
    let in_water = b.leaf(Leaf::IsTargetInWater);
    let any = b.or(&[r30, swimming, in_water]);
    let too_far = b.not(any);
    let straight = b.leaf(Leaf::CrocHasStraightPathToTarget);

    let root = b.named("Root", Kind::Nothing);
    let alive = b.named("Alive", Kind::Nothing);
    let reachable = b.named("Reachable", Kind::Nothing);
    let on_nav = b.named("OnNavmesh", Kind::Nothing);
    let roaming = b.named("Roaming", Kind::Nothing);
    let has_target = b.named("Has target", Kind::Nothing);
    let post_idle = b.named("Random post idle wait", Kind::Nothing);

    b.tick(alive, dead, death);
    let t = b.leaf(Leaf::IsNavmeshReady);
    b.tick(wait, roam, t);
    let t = b.not_leaf(Leaf::IsNavmeshReady);
    b.tick(on_nav, wait, t);

    let t = b.leaf(Leaf::HasTarget);
    b.0.branch_to(roaming, charge, t, flee, too_far);
    let t = b.leaf(Leaf::SeesFood);
    b.tick(roaming, approach_food, t);
    let t = b.dead();
    b.fail(roam, dead, Some(t));
    b.end(roam, random_idle, Some(not_swimming));
    b.end(roam, post_idle, None);
    b.end(random_idle, post_idle, None);
    let t = b.elapsed_rand(7.0, 14.0);
    b.tick(post_idle, roam, t);
    b.kids(roaming, &[roam, random_idle, post_idle]);

    let t = b.not_leaf(Leaf::HasTarget);
    b.tick(has_target, roam, t);
    b.tick(has_target, flee, encounter_end);
    let t = b.leaf(Leaf::TargetIsInSafeZone);
    b.tick(has_target, flee, t);
    let t = b.leaf(Leaf::IsTargetProtectedByMount);
    b.tick(has_target, flee, t);

    let a = b.cooldown(30.0);
    let c = b.leaf(Leaf::IsTargetTooFarFromWater { max: 30.0 });
    let t = b.and(&[a, c]);
    b.tick(reachable, flee, t);
    let a = b.elapsed(15.0);
    let c = b.not_leaf(in_range(15.0));
    let t = b.and(&[not_swimming, a, c]);
    b.tick(charge, flee, t);
    let a = b.cooldown(6.0);
    let c = b.leaf(Leaf::TargetInFront { angle: 45.0 });
    let d = b.leaf(Leaf::TargetInRange { range: 5.0, predict: 0.46 });
    let t = b.and(&[not_swimming, a, c, d, straight]);
    b.tick(charge, belly_flop, t);
    let a = b.cooldown(5.0);
    let c = b.not_leaf(Leaf::TargetInFront { angle: 80.0 });
    let d = b.leaf(in_range(5.0));
    let t = b.and(&[not_swimming, a, c, d, straight]);
    b.tick(charge, intimidate_turn, t);
    let a = b.leaf(Leaf::TargetInRange { range: 2.0, predict: 0.5 });
    let t = b.and(&[not_swimming, a, straight]);
    b.tick(charge, static_attack, t);
    let a = b.leaf(Leaf::TargetInRange { range: 5.65, predict: 0.85 });
    let t = b.and(&[swimming, a, straight]);
    b.tick(charge, swim_attack, t);
    let a = b.slow(Leaf::CanReachTarget);
    let a = b.not(a);
    let t = b.and(&[not_swimming, a]);
    b.tick(charge, to_foundation, t);
    b.fail(charge, to_foundation, None);
    b.tick(intimidate, charge, hurt_t);
    let a = b.elapsed(0.25);
    let c = b.leaf(in_range(4.0));
    let t = b.and(&[a, c]);
    b.tick(intimidate, charge, t);
    let a = b.elapsed(1.5);
    let c = b.leaf(in_range(6.0));
    let t = b.and(&[a, c]);
    b.tick(intimidate, charge, t);
    let shared = b.not_leaf(Leaf::TargetInFront { angle: 70.0 });
    let t2 = b.cooldown(5.0);
    b.0.branch_to(intimidate, charge, shared, intimidate_turn, t2);
    b.end(intimidate, charge, None);
    b.kids(reachable, &[charge, intimidate]);
    let t = b.slow(Leaf::CanReachTarget);
    b.tick(to_foundation, charge, t);
    b.fail(to_foundation, flee, None);
    b.end(to_foundation, break_foundation, None);
    b.kids(has_target, &[reachable, to_foundation]);

    b.0.branch_to(approach_food, charge, hurt_t, flee, too_far);
    let t = b.leaf(in_range(8.0));
    b.tick(approach_food, charge, t);
    let t = b.not_leaf(Leaf::SeesFood);
    b.tick(approach_food, roam, t);
    b.fail(approach_food, roam, None);
    b.end(approach_food, bring_food, None);
    b.0.branch_to(bring_food, charge, hurt_t, flee, too_far);
    let t = b.leaf(in_range(8.0));
    b.tick(bring_food, charge, t);
    b.fail(bring_food, roam, None);
    b.end(bring_food, roam, None);
    let a = b.not_leaf(Leaf::TargetInFront { angle: 30.0 });
    let t = b.and(&[not_swimming, a]);
    b.end(belly_flop, intimidate_turn, Some(t));
    b.end(belly_flop, intimidate_snap, Some(not_swimming));
    b.end(belly_flop, charge, None);
    b.end(break_foundation, charge, None);
    b.end(swim_attack, charge, None);
    b.end(static_attack, intimidate_snap, None);
    b.end(intimidate_snap, intimidate, None);
    let t = b.leaf(in_range(6.0));
    b.end(intimidate_turn, intimidate_snap, Some(t));
    b.end(intimidate_turn, charge, None);
    let a = b.elapsed(3.0);
    let c = b.leaf(in_range(8.0));
    let t = b.and(&[not_swimming, a, c]);
    b.tick(flee, intimidate, t);
    b.tick(flee, dive_roam, swimming);
    let t = b.dead();
    b.fail(flee, dead, Some(t));
    let t = b.not_leaf(Leaf::TooFarFromWater { max: 20.0 });
    b.end(flee, dive_roam, Some(t));
    b.end(flee, roam, None);
    let a = b.not_leaf(Leaf::IsTargetProtectedByMount);
    let c = b.leaf(Leaf::IsTargetInWater);
    let d = b.leaf(in_range(8.0));
    let e = b.slow(Leaf::IsTargetOnNavmesh);
    let near_on_nav = b.and(&[d, e]);
    let reach = b.or(&[c, near_on_nav]);
    let t = b.and(&[a, reach]);
    b.tick(dive_roam, charge, t);
    let t = b.not_leaf(in_range(50.0));
    b.tick(dive_roam, roam, t);
    let t = b.dead();
    b.fail(dive_roam, dead, Some(t));
    b.kids(
        on_nav,
        &[roaming, has_target, approach_food, bring_food, belly_flop, break_foundation, swim_attack, static_attack, intimidate_snap, intimidate_turn, flee, dive_roam],
    );
    b.kids(alive, &[wait, on_nav]);
    b.kids(root, &[alive, dead]);

    let debug = b.debug_move_to(alive);
    let h = CrocHandles {
        death,
        hurt: hurt_t,
        encounter_end,
        approach_food,
        bring_food,
        intimidate,
        dead,
        wait,
        debug,
    };
    (f, h)
}

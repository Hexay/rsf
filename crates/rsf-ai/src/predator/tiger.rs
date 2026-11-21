//! `TigerFSM.InitShared`: per state, transitions in vanilla's add order (evaluation order).

use super::{B, Kind, Leaf, in_range};
use crate::fsm::mount::DebugMove;
use crate::fsm::states::{SPRINT, gait};
use crate::fsm::{Fsm, Host, StateId, TransId};

/// `TigerFSM.chargeRange` (a server convar).
pub const CHARGE_RANGE: f32 = 20.0;

/// The prefab and convar values `InitShared` reads into guards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TigerParams {
    /// `attack.range` (`State_DeadlyAttack`).
    pub attack_range: f32,
    pub charge_range: f32,
}

impl Default for TigerParams {
    fn default() -> Self {
        Self { attack_range: 4.0, charge_range: CHARGE_RANGE }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TigerHandles {
    pub death: TransId,
    pub hurt: TransId,
    pub stagger: TransId,
    pub fire_melee: TransId,
    pub encounter_end: TransId,
    pub hurt_state: StateId,
    pub dead: StateId,
    pub charge: StateId,
    pub attack: StateId,
    pub attack_unreachable: StateId,
    pub wait: StateId,
    pub debug: DebugMove,
}

/// port: Rust.Ai.Gen2.TigerFSM.InitShared
/// Builds the graph; [`super::start`] at `handles.wait` then runs it. Its unused "Step forward"
/// and the `roar` field never join the graph.
pub fn build<H: Host<State = Kind, Leaf = Leaf>>(p: &TigerParams) -> (Fsm<H>, TigerHandles) {
    let mut f = Fsm::<H>::default();
    let mut b = B(&mut f);
    let random_idle = b.default_named("State_PlayRandomAnimation", Kind::PlayRandomAnimation);
    let roam = b.default_named("State_Roam", Kind::Roam);
    let approach = b.default_named("State_CircleDynamic", Kind::CircleDynamic);
    let fast_sneak = b.default_named("State_FastSneak", Kind::FastSneak);
    let growl_fire = b.default_named("State_Growl", Kind::Growl);
    let charge = b.default_named("State_MoveToTarget", Kind::MoveToTarget { gait: None, deceleration: None });
    let observe = b.default_named("State_Observe", Kind::Observe);
    let attack = b.default_named("State_DeadlyAttack", Kind::DeadlyAttack);
    let combo_circle = b.default_named("State_Circle", Kind::Circle { radius: None, gait: None });
    let hurt = b.default_named("State_HurtWithAdditive", Kind::HurtWithAdditive);
    let flee = b.default_named("State_FleeToHide", Kind::FleeToHide);
    let perma_flee = b.default_named("State_Flee", Kind::Flee { distance: None, desired: None });
    let dead = b.default_named("State_Dead", Kind::Dead);
    let approach_food = b.default_named("State_ApproachFood", Kind::ApproachFood);
    let eat_food = b.default_named("State_EatFood", Kind::EatFood);
    let sleep = b.default_named("State_PlayAnimLoop", Kind::PlayAnimLoop);
    let attack_unreachable = b.default_named("State_AttackUnreachableWarped", Kind::AttackUnreachableWarped);
    let drag_corpse = b.default_named("State_DragCorpse", Kind::DragCorpse);

    let wait = b.named("WaitForNavMesh", Kind::Nothing);
    let go_last_slow = b.named("Go to last destination slow", Kind::MoveToLastReachable { gait: gait::JOG });
    let go_last = b.named("Go to last destination", Kind::MoveToLastReachable { gait: SPRINT });
    let death = b.triggerable();
    let hurt_t = b.triggerable();
    let stagger = b.triggerable();
    let fire_melee = b.triggerable();
    let encounter_end = b.triggerable();

    let root = b.named("Root", Kind::Nothing);
    let alive = b.named("Alive", Kind::Nothing);
    let on_nav = b.named("OnNavmesh", Kind::Nothing);
    let food = b.named("Food", Kind::Nothing);
    let roaming = b.named("Roaming", Kind::Nothing);
    let has_target = b.named("Has target", Kind::Nothing);
    let ready = b.named("Ready to strike", Kind::Nothing);
    let not_hurt = b.named("Not hurt", Kind::Nothing);
    let post_idle = b.named("Random post idle wait", Kind::Nothing);

    let growled_twice = b.not_leaf(Leaf::BlackboardCounterGte { key: "AlreadyGrowled", min: 2 });
    let cd = b.cooldown(6.0);
    let near_fire = b.leaf(Leaf::TargetIsNearFire { only_close: true });
    let growl_t = b.and_all(&[growled_twice, cd, near_fire]);
    let watched3 = b.leaf(Leaf::IsWatchedByTarget { min_time: 3.0, require_aiming: true, wants_watched: true });
    let threat = b.or(&[hurt_t, watched3]);
    let watched05 = b.leaf(Leaf::IsWatchedByTarget { min_time: 0.5, require_aiming: true, wants_watched: true });
    let threat2 = b.or(&[hurt_t, watched05]);

    b.tick(alive, dead, death);
    let t = b.leaf(Leaf::IsNavmeshReady);
    b.tick(wait, roam, t);
    let t = b.not_leaf(Leaf::IsNavmeshReady);
    b.tick(on_nav, wait, t);
    b.tick(not_hurt, hurt, stagger);

    let t = b.leaf(Leaf::HasTarget);
    b.tick(roaming, approach, t);
    let t = b.leaf(Leaf::SeesFood);
    b.tick(roaming, approach_food, t);
    let t = b.chance(0.25);
    b.end(roam, sleep, Some(t));
    let t = b.dead();
    b.fail(roam, dead, Some(t));
    b.end(roam, random_idle, None);
    b.end(sleep, roam, None);
    b.end(random_idle, post_idle, None);
    let t = b.elapsed_rand(0.0, 3.0);
    b.tick(post_idle, roam, t);
    b.kids(roaming, &[roam, sleep, random_idle, post_idle]);

    let t = b.not_leaf(Leaf::HasTarget);
    b.tick(has_target, roam, t);
    b.tick(has_target, perma_flee, encounter_end);
    let t = b.leaf(Leaf::TargetIsInSafeZone);
    b.tick(has_target, perma_flee, t);
    let a = b.slow(Leaf::IsInWater { min_depth: 0.0 });
    let c = b.leaf(Leaf::IsTargetInWater);
    let t = b.or(&[a, c]);
    b.tick(has_target, perma_flee, t);

    b.tick(ready, growl_fire, growl_t);
    let a = b.leaf(Leaf::SeesFood);
    let c = b.not_leaf(Leaf::HasBlackboardBool { key: "TriedToApproachUnreachableFood" });
    let t = b.and(&[a, c]);
    b.tick(ready, approach_food, t);
    let t = b.leaf(in_range(10.0));
    b.tick(ready, charge, t);
    let a = b.leaf(in_range(p.charge_range));
    let t = b.and(&[a, threat]);
    b.tick(ready, charge, t);
    let a = b.not_leaf(in_range(p.charge_range));
    let t = b.and(&[a, threat2]);
    b.tick(ready, flee, t);
    let a = b.not_leaf(Leaf::HasBlackboardBool { key: "AlreadyGrowled" });
    let c = b.leaf(Leaf::IsWatchedByTarget { min_time: 1.5, require_aiming: false, wants_watched: true });
    let d = b.not_leaf(in_range(15.0));
    let t = b.and_all(&[a, c, d]);
    b.tick(approach, observe, t);
    let t = b.not_leaf(Leaf::IsInTargetViewCone { angle: 70.0 });
    b.tick(approach, fast_sneak, t);
    b.fail(approach, go_last_slow, None);
    let t = b.leaf(Leaf::IsInTargetViewCone { angle: 60.0 });
    b.tick(fast_sneak, approach, t);
    b.fail(fast_sneak, go_last_slow, None);
    let t = b.leaf(Leaf::IsWatchedByTarget { min_time: 1.5, require_aiming: false, wants_watched: false });
    b.tick(observe, approach, t);
    let a = b.elapsed_rand(8.0, 12.0);
    let c = b.leaf(in_range(p.charge_range));
    let t = b.and(&[a, c]);
    b.tick(observe, charge, t);
    b.fail(observe, go_last_slow, None);
    b.kids(ready, &[approach, fast_sneak, observe]);

    let a = b.leaf(in_range(p.attack_range));
    let c = b.leaf(Leaf::HasStraightPathToTarget);
    let t = b.and(&[a, c]);
    b.tick(charge, attack, t);
    let c = b.slow(Leaf::CanReachTarget);
    let t = b.not(c);
    b.tick(charge, go_last, t);
    let t = b.elapsed(5.0);
    b.tick(charge, approach, t);
    b.fail(charge, go_last, None);
    let t = b.leaf(Leaf::IsTargetDown);
    b.end(attack, combo_circle, Some(t));
    b.end(attack, flee, None);
    let t = b.elapsed_rand(0.75, 1.5);
    b.tick(combo_circle, charge, t);
    b.fail(combo_circle, go_last, None);
    b.end(combo_circle, charge, None);
    let t = b.leaf(in_range(2.0));
    b.tick(growl_fire, attack, t);
    b.end(growl_fire, approach, None);
    let t2 = b.leaf(in_range(p.charge_range));
    b.0.branch_to(go_last_slow, perma_flee, threat2, go_last, t2);
    b.tick(go_last_slow, perma_flee, fire_melee);
    let t = b.slow(Leaf::CanReachTarget);
    b.tick(go_last_slow, approach, t);
    b.fail(go_last_slow, perma_flee, None);
    b.end(go_last_slow, attack_unreachable, None);
    b.tick(go_last, perma_flee, fire_melee);
    let t = b.slow(Leaf::CanReachTarget);
    b.tick(go_last, charge, t);
    b.fail(go_last, perma_flee, None);
    b.end(go_last, attack_unreachable, None);
    let t = b.dead();
    b.fail(flee, dead, Some(t));
    b.end(flee, approach, None);
    b.kids(has_target, &[ready, charge, attack, combo_circle, growl_fire, go_last_slow, go_last, flee]);

    b.tick(food, growl_fire, growl_t);
    b.tick(food, flee, threat2);
    let t = b.not_leaf(Leaf::SeesFood);
    b.tick(approach_food, roam, t);
    let t = b.leaf(in_range(10.0));
    b.tick(approach_food, charge, t);
    b.fail(approach_food, roam, None);
    b.end(approach_food, eat_food, None);
    let t = b.not_leaf(Leaf::SeesFood);
    b.tick(eat_food, roam, t);
    let t = b.leaf(in_range(20.0));
    b.tick(eat_food, drag_corpse, t);
    b.fail(eat_food, roam, None);
    b.end(eat_food, roam, None);
    let t = b.leaf(in_range(3.0));
    b.tick(drag_corpse, attack, t);
    let a = b.elapsed(1.0);
    let c = b.leaf(in_range(12.0));
    let t = b.and(&[a, c]);
    b.tick(drag_corpse, perma_flee, t);
    let t = b.not_leaf(in_range(30.0));
    b.tick(drag_corpse, eat_food, t);
    b.fail(drag_corpse, perma_flee, None);
    b.end(drag_corpse, perma_flee, None);
    b.kids(food, &[approach_food, eat_food, drag_corpse]);

    let t = b.dead();
    b.fail(perma_flee, dead, Some(t));
    b.end(perma_flee, roam, None);
    b.kids(not_hurt, &[roaming, has_target, food, perma_flee]);
    b.end(hurt, flee, None);
    b.kids(on_nav, &[not_hurt, hurt]);

    b.fail(attack_unreachable, perma_flee, None);
    let t = b.leaf(Leaf::HasBlackboardBool { key: "HitDuringCharge" });
    b.end(attack_unreachable, perma_flee, Some(t));
    b.end(attack_unreachable, flee, None);
    b.kids(alive, &[wait, on_nav, attack_unreachable]);
    b.kids(root, &[alive, dead]);

    let debug = b.debug_move_to(alive);
    let h = TigerHandles {
        death,
        hurt: hurt_t,
        stagger,
        fire_melee,
        encounter_end,
        hurt_state: hurt,
        dead,
        charge,
        attack,
        attack_unreachable,
        wait,
        debug,
    };
    (f, h)
}

//! `Wolf2FSM.InitShared`: per state, transitions in vanilla's add order (evaluation order).

use std::collections::HashMap;

use super::{B, HEALTH_BELOW_DEFAULT, Kind, Leaf, in_range};
use crate::fsm::mount::DebugMove;
use crate::fsm::states::{SPRINT, gait};
use crate::fsm::{Fsm, Host, StateId, TransId};

/// The prefab values `InitShared` reads into guards, and its public states' serialized `_Name`s.
#[derive(Debug, Clone, PartialEq)]
pub struct WolfParams {
    /// `reacCircle.radius`.
    pub reac_circle_radius: f32,
    /// `flee.desiredDistance`.
    pub flee_desired_distance: f32,
    /// Field (`randomIdle`, `roam` …) → its `_Name`; absent = the class default.
    pub names: HashMap<String, String>,
}

impl Default for WolfParams {
    fn default() -> Self {
        Self { reac_circle_radius: 16.0, flee_desired_distance: 50.0, names: HashMap::new() }
    }
}

/// `Wolf2FSM`'s public state fields and their classes, in declaration order.
pub const STATES: [(&str, &str); 23] = [
    ("randomIdle", "State_PlayRandomAnimation"),
    ("roam", "State_Roam"),
    ("howl", "State_Howl"),
    ("approach", "State_CircleDynamic"),
    ("bark", "State_Bark"),
    ("growlFire", "State_Growl"),
    ("approachFire", "State_ApproachFire"),
    ("fleeFire", "State_FleeFire"),
    ("charge", "State_MoveToTarget"),
    ("attack", "State_Attack"),
    ("leapAway", "State_PlayAnimationRM"),
    ("reacCircle", "State_Circle"),
    ("fastApproach", "State_CircleDynamic"),
    ("hurt", "State_WolfHurt"),
    ("intimidated", "State_Intimidated"),
    ("flee", "State_Flee"),
    ("fleeForHowl", "State_Flee"),
    ("dead", "State_Dead"),
    ("approachFood", "State_ApproachFood"),
    ("eatFood", "State_EatFood"),
    ("growlFood", "State_PlayAnimationRM"),
    ("sleep", "State_PlayAnimLoop"),
    ("attackUnreachable", "State_AttackUnreachable"),
];

impl WolfParams {
    /// `FSMStateBase.Name` of public state `field`: its `_Name`, else the class default.
    pub fn name(&self, field: &str) -> String {
        if let Some(n) = self.names.get(field).filter(|n| !n.is_empty()) {
            return n.clone();
        }
        let class = STATES.iter().find(|s| s.0 == field).map_or(field, |s| s.1);
        crate::fsm::default_state_name(class)
    }

    /// The state whose prefab record holds `state`'s fields: a [`build`] clone's source (Circle
    /// short fire clones the code-only Combo circle: no record).
    pub fn record_name(&self, state: &str) -> String {
        match state {
            "Leap away unreachable" => self.name("leapAway"),
            "Charge fire" => self.name("charge"),
            "Attack fire" => self.name("attack"),
            s => s.to_owned(),
        }
    }
}

/// The guards fired from outside the tick, and the states `Hurt` compares against.
#[derive(Debug, Clone, Copy)]
pub struct WolfHandles {
    pub death: TransId,
    pub hurt: TransId,
    /// `FireMeleeTrans` (`SenseComponent.onFireMelee`).
    pub fire_melee: TransId,
    /// `EncounterEndTrans` (`NPCEncounterTimer.onShouldGiveUp`).
    pub encounter_end: TransId,
    pub bark: TransId,
    pub ally_hurt_nearby: TransId,
    pub howl: TransId,
    pub hurt_state: StateId,
    pub dead: StateId,
    pub wait: StateId,
    pub debug: DebugMove,
}

/// port: Rust.Ai.Gen2.Wolf2FSM.InitShared
/// Builds the graph; [`super::start`] at `handles.wait` then runs it.
pub fn build<H: Host<State = Kind, Leaf = Leaf>>(p: &WolfParams) -> (Fsm<H>, WolfHandles) {
    let mut f = Fsm::<H>::default();
    let mut b = B(&mut f);
    let mut field = |f: &str, k: Kind| b.named(&p.name(f), k);
    let random_idle = field("randomIdle", Kind::PlayRandomAnimation);
    let roam = field("roam", Kind::Roam);
    let howl = field("howl", Kind::Howl);
    let approach = field("approach", Kind::CircleDynamic);
    let bark = field("bark", Kind::Bark);
    let growl_fire = field("growlFire", Kind::Growl);
    let approach_fire = field("approachFire", Kind::ApproachFire);
    let flee_fire = field("fleeFire", Kind::FleeFire);
    let charge = field("charge", Kind::MoveToTarget { gait: None, deceleration: None });
    let attack = field("attack", Kind::Attack);
    let leap_away = field("leapAway", Kind::PlayAnimationRM);
    let reac_circle = field("reacCircle", Kind::Circle { radius: None, gait: None });
    let fast_approach = field("fastApproach", Kind::CircleDynamic);
    let hurt = field("hurt", Kind::WolfHurt);
    let intimidated = field("intimidated", Kind::Intimidated);
    let flee = field("flee", Kind::Flee { distance: None, desired: None });
    let flee_for_howl = field("fleeForHowl", Kind::Flee { distance: None, desired: None });
    let dead = field("dead", Kind::Dead);
    let approach_food = field("approachFood", Kind::ApproachFood);
    let eat_food = field("eatFood", Kind::EatFood);
    let growl_food = field("growlFood", Kind::PlayAnimationRM);
    let sleep = field("sleep", Kind::PlayAnimLoop);
    let attack_unreachable = field("attackUnreachable", Kind::AttackUnreachable);

    let wait = b.named("WaitForNavMesh", Kind::Nothing);
    let combo_circle = b.named("Combo circle", Kind::Circle { radius: Some(2.0), gait: Some(SPRINT) });
    let step_forward = b.named("Step forward", Kind::MoveToTarget { gait: Some(gait::WALK), deceleration: Some(6.0) });
    let go_last = b.named("Go to last destination", Kind::MoveToLastReachable { gait: SPRINT });
    let leap_unreachable = b.0.clone_state(leap_away);
    b.0.states[leap_unreachable.0 as usize].name = "Leap away unreachable".into();
    let flee_after_attack = b.named("Flee fire after attack", Kind::Flee { distance: Some(8.0), desired: Some(16.0) });
    let circle_short_fire = b.0.clone_state(combo_circle);
    b.0.states[circle_short_fire.0 as usize].name = "Circle short fire".into();
    let charge_fire = b.0.clone_state(charge);
    b.0.states[charge_fire.0 as usize].name = "Charge fire".into();
    let attack_fire = b.0.clone_state(attack);
    b.0.states[attack_fire.0 as usize].name = "Attack fire".into();

    let death = b.triggerable();
    let hurt_t = b.triggerable();
    let fire_melee = b.triggerable();
    let encounter_end = b.triggerable();
    let bark_t = b.triggerable();
    let ally_hurt = b.triggerable();
    let howl_t = b.triggerable();

    let root = b.named("Root", Kind::Nothing);
    let alive = b.named("Alive", Kind::Nothing);
    let on_nav = b.named("OnNavmesh", Kind::Nothing);
    let food = b.named("Food", Kind::Nothing);
    let roaming = b.named("Roaming", Kind::Nothing);
    let has_target = b.named("Has target", Kind::Nothing);
    let not_hurt = b.named("Not hurt", Kind::Nothing);
    let no_fire = b.named("No fire", Kind::Nothing);
    let reachable = b.named("Reachable", Kind::Nothing);
    let unreachable = b.named("Unreachable", Kind::Nothing);
    let fire = b.named("Fire", Kind::Nothing);
    let fire_melee_reac = b.named("Fire melee reac", Kind::Nothing);
    let ready_to_help = b.named("Ready to help", Kind::Nothing);
    let fire_entry = b.named("Fire entry", Kind::Nothing);
    let combat_entry = b.named("Combat entry", Kind::Nothing);
    let post_idle = b.named("Random post idle wait", Kind::Nothing);

    b.tick(alive, dead, death);
    let t = b.leaf(Leaf::IsNavmeshReady);
    b.tick(wait, roam, t);
    let t = b.not_leaf(Leaf::IsNavmeshReady);
    b.tick(on_nav, wait, t);
    b.tick(not_hurt, hurt, hurt_t);

    b.tick(roaming, approach, howl_t);
    let t = b.leaf(Leaf::HasTarget);
    b.tick(roaming, combat_entry, t);
    let t = b.leaf(Leaf::SeesFood);
    b.tick(roaming, approach_food, t);
    let t = b.dead();
    b.fail(roaming, dead, Some(t));
    let t = b.chance(0.25);
    b.end(roam, sleep, Some(t));
    b.end(roam, random_idle, None);
    b.end(sleep, roam, None);
    b.end(random_idle, post_idle, None);
    let t = b.elapsed_rand(0.0, 3.0);
    b.tick(post_idle, roam, t);
    b.kids(roaming, &[roam, sleep, random_idle, post_idle]);

    let t = b.not_leaf(Leaf::HasTarget);
    b.tick(has_target, roam, t);
    b.tick(has_target, flee, encounter_end);
    let t = b.leaf(Leaf::TargetIsInSafeZone);
    b.tick(has_target, flee, t);

    let a = b.slow(Leaf::IsInWater { min_depth: 0.0 });
    let c = b.leaf(Leaf::IsTargetInWater);
    let t = b.or(&[a, c]);
    b.tick(reachable, flee, t);
    b.fail(reachable, go_last, None);

    let t = b.leaf(Leaf::TargetIsNearFire { only_close: true });
    b.tick(no_fire, fire_entry, t);
    let t = b.not_leaf(Leaf::HasBlackboardBool { key: "WolfNearbyAlreadyHowled" });
    b.tick(combat_entry, howl, t);
    let t = b.always();
    b.tick(combat_entry, approach, t);
    let c = b.leaf(Leaf::TargetIsNearFire { only_close: false });
    let t = b.and_all(&[ally_hurt, c]);
    b.tick(ready_to_help, flee, t);
    b.tick(ready_to_help, fast_approach, ally_hurt);
    b.tick(ready_to_help, charge, bark_t);
    let t = b.leaf(in_range(12.0));
    b.tick(howl, approach, t);
    b.end(howl, approach, None);
    let shared = b.leaf(in_range(12.0));
    let t2 = b.not_leaf(Leaf::HasBlackboardBool { key: "WolfNearbyAlreadyBarked" });
    b.0.branch_to(approach, charge, shared, bark, t2);
    let a = b.leaf(Leaf::SeesFood);
    let c = b.not_leaf(Leaf::HasBlackboardBool { key: "TriedToApproachUnreachableFood" });
    let t = b.and_all(&[a, c]);
    b.tick(approach, approach_food, t);
    b.kids(ready_to_help, &[howl, approach]);
    let t = b.leaf(in_range(2.0));
    b.tick(bark, charge, t);
    b.end(bark, charge, None);
    b.tick(charge, fast_approach, ally_hurt);
    let a = b.leaf(in_range(2.0));
    let c = b.leaf(Leaf::HasStraightPathToTarget);
    let t = b.and(&[a, c]);
    b.tick(charge, attack, t);
    let t = b.elapsed(5.0);
    b.tick(charge, approach, t);
    b.fail(charge, go_last, None);
    let t = b.not_leaf(Leaf::TargetInFront { angle: 120.0 });
    b.end(attack, leap_away, Some(t));
    b.end(attack, combo_circle, None);
    b.end(leap_away, combo_circle, None);
    let t = b.elapsed_rand(0.75, 1.5);
    b.tick(combo_circle, charge, t);
    b.end(combo_circle, charge, None);
    b.tick(reac_circle, reac_circle, ally_hurt);
    let t = b.elapsed_rand(2.0, 4.0);
    b.tick(reac_circle, charge, t);
    b.end(reac_circle, charge, None);
    let t = b.leaf(in_range(p.reac_circle_radius + 5.0));
    b.tick(fast_approach, reac_circle, t);
    b.tick(fast_approach, charge, bark_t);
    b.end(flee_for_howl, howl, None);
    b.kids(no_fire, &[combat_entry, ready_to_help, bark, charge, attack, leap_away, combo_circle, reac_circle, fast_approach, flee_for_howl]);

    b.fail(fire, flee, None);
    b.tick(fire, flee, ally_hurt);
    let t = b.leaf(in_range(12.0));
    b.tick(fire_entry, intimidated, t);
    let t = b.not_leaf(Leaf::HasBlackboardBool { key: "AlreadyGrowled" });
    b.tick(fire_entry, growl_fire, t);
    let t = b.always();
    b.tick(fire_entry, approach_fire, t);
    let t2 = b.chance(0.75);
    b.0.branch_to(fire_melee_reac, intimidated, fire_melee, growl_fire, t2);
    let t = b.leaf(in_range(5.0));
    b.tick(approach_fire, circle_short_fire, t);
    let t = b.not_leaf(Leaf::TargetIsNearFire { only_close: false });
    b.tick(approach_fire, fast_approach, t);
    let t = b.not_leaf(in_range(21.0));
    b.tick(approach_fire, fast_approach, t);
    let t = b.leaf(in_range(5.0));
    b.tick(step_forward, circle_short_fire, t);
    let t = b.elapsed_rand(1.0, 3.0);
    b.tick(step_forward, approach_fire, t);
    b.kids(fire_melee_reac, &[approach_fire, step_forward]);
    b.tick(growl_fire, intimidated, fire_melee);
    let t = b.leaf(in_range(5.0));
    b.tick(growl_fire, circle_short_fire, t);
    b.end(growl_fire, approach_fire, None);
    let t = b.elapsed_rand(0.5, 1.25);
    b.tick(circle_short_fire, charge_fire, t);
    b.end(circle_short_fire, charge_fire, None);
    let a = b.leaf(in_range(2.0));
    let c = b.leaf(Leaf::HasStraightPathToTarget);
    let t = b.and(&[a, c]);
    b.tick(charge_fire, attack_fire, t);
    b.end(attack_fire, flee_after_attack, None);
    b.end(intimidated, flee_fire, None);
    b.end(flee_fire, step_forward, None);
    b.end(flee_after_attack, step_forward, None);
    b.kids(fire, &[fire_entry, fire_melee_reac, growl_fire, circle_short_fire, charge_fire, attack_fire, intimidated, flee_fire, flee_after_attack]);
    b.kids(reachable, &[no_fire, fire]);

    b.fail(go_last, flee, None);
    b.tick(go_last, flee, fire_melee);
    let t = b.slow(Leaf::CanReachTarget);
    b.tick(go_last, charge, t);
    let t = b.slow(Leaf::CanReachTarget);
    b.end(go_last, charge, Some(t));
    b.end(go_last, attack_unreachable, None);
    b.end(go_last, flee, None);
    b.end(leap_unreachable, go_last, None);
    b.kids(unreachable, &[go_last, leap_unreachable]);
    let t = b.dead();
    b.fail(flee, dead, Some(t));
    let t = b.leaf(in_range(p.flee_desired_distance));
    b.end(flee, fast_approach, Some(t));
    b.end(flee, roam, None);
    b.kids(has_target, &[reachable, unreachable, flee]);

    let t = b.leaf(Leaf::TargetIsNearFire { only_close: true });
    b.tick(food, fire_entry, t);
    b.tick(food, approach, howl_t);
    b.tick(food, fast_approach, ally_hurt);
    b.tick(food, charge, bark_t);
    let t = b.not_leaf(Leaf::SeesFood);
    b.tick(food, roam, t);
    let t = b.leaf(in_range(12.0));
    b.tick(approach_food, growl_food, t);
    b.fail(approach_food, roam, None);
    b.end(approach_food, eat_food, None);
    let t = b.leaf(in_range(12.0));
    b.tick(eat_food, growl_food, t);
    b.fail(eat_food, roam, None);
    b.end(eat_food, roam, None);
    let t = b.leaf(in_range(5.0));
    b.tick(growl_food, bark, t);
    let t = b.leaf(in_range(12.0));
    b.end(growl_food, bark, Some(t));
    b.end(growl_food, approach_food, None);
    b.kids(food, &[approach_food, eat_food, growl_food]);
    b.kids(not_hurt, &[roaming, has_target, food]);

    let t = b.leaf(Leaf::IsHealthBelow { fraction: HEALTH_BELOW_DEFAULT });
    b.end(hurt, flee, Some(t));
    let t = b.leaf(Leaf::HasBlackboardBool { key: "HitByFire" });
    b.end(hurt, flee, Some(t));
    let t = b.leaf(Leaf::TargetIsNearFire { only_close: false });
    b.end(hurt, flee, Some(t));
    let t = b.not_leaf(in_range(50.0));
    b.end(hurt, flee, Some(t));
    let t = b.leaf(Leaf::InitialAlliesNotFighting);
    b.end(hurt, flee_for_howl, Some(t));
    let a = b.chance(0.5);
    let c = b.leaf(in_range(12.0));
    let t = b.and_all(&[a, c]);
    b.end(hurt, charge, Some(t));
    let t = b.leaf(in_range(p.reac_circle_radius + 5.0));
    b.end(hurt, reac_circle, Some(t));
    b.end(hurt, fast_approach, None);
    b.kids(on_nav, &[not_hurt, hurt]);

    b.fail(attack_unreachable, flee, None);
    let t = b.leaf(Leaf::TargetIsNearFire { only_close: false });
    b.end(attack_unreachable, flee, Some(t));
    b.end(attack_unreachable, leap_unreachable, None);
    b.kids(alive, &[wait, on_nav, attack_unreachable]);
    b.kids(root, &[alive, dead]);

    let debug = b.debug_move_to(alive);
    let h = WolfHandles {
        death,
        hurt: hurt_t,
        fire_melee,
        encounter_end,
        bark: bark_t,
        ally_hurt_nearby: ally_hurt,
        howl: howl_t,
        hurt_state: hurt,
        dead,
        wait,
        debug,
    };
    (f, h)
}

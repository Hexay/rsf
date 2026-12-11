//! A predator graph's state bodies, one per state, built from its prefab record (the state's
//! serialized fields, `prefab::Prefab::states`) and the [`Kind`]'s `InitShared` overrides. Built
//! once with the graph: a vanilla `Clone()` copies its source's fields as `InitShared` left them, so
//! a clone's body is its source record's, fresh. Dispatch: [`super::dispatch`].

use serde_json::Value;

use super::Kind;
use crate::animal::bodies::{clips, dead, f, flag, flee, int, move_to, roam};
use crate::animal::chase::{Flee, MoveToTarget};
use crate::animal::dead::Dead;
use crate::animal::sea_turtle::TurtleFlee;
use crate::animal::states::Roam;
use crate::animal::swimming_fsm::RoamWater;
use crate::fsm::states::generic::Drift;
use crate::fsm::states::anim::{PlayAnimLoop, PlayAnimation, PlayBase};
use crate::fsm::states::attack::{Attack, AttackWithTracking, BITE};
use crate::fsm::states::croc::{CrocCharge, CrocIntimidate, CrocTurn};
use crate::fsm::states::circle::{Circle, CircleDynamic};
use crate::fsm::states::fire::{FleeFire, PlayRandom};
use crate::fsm::states::food::{ApproachFood, EatFood};
use crate::fsm::states::movers::plain;
use crate::fsm::states::react::Hurt;
use crate::fsm::states::reachable::MoveToLastReachable;
use crate::fsm::states::unreachable::AttackUnreachable;
use crate::life::record::{Rec, f32_hex};

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// A container, `WaitForNavMesh`, or a kind no server graph builds (dispatch.rs).
    None,
    /// `State_PlayAnimation` / `_RM` and their subclasses (Howl, Bark, Growl, Intimidated, Hurt's base).
    Play(PlayAnimation),
    Random(PlayRandom),
    Loop(PlayAnimLoop),
    Roam(Roam),
    Circle(Circle),
    /// `State_CircleDynamic` / `State_ApproachFire`.
    Dynamic(CircleDynamic),
    Move(MoveToTarget),
    Attack(Attack),
    Hurt(Hurt),
    Flee(Flee),
    FleeFire(FleeFire),
    Dead(Dead),
    ApproachFood(ApproachFood),
    EatFood(EatFood),
    Reachable(MoveToLastReachable),
    Unreachable(AttackUnreachable),
    Tracking(AttackWithTracking),
    Charge(CrocCharge),
    Intimidate(CrocIntimidate),
    Turn(CrocTurn),
    Drift(Drift),
    RoamWater(RoamWater),
    /// `SwimmingNPCFSM.State_Deactivate` (no fields).
    Deactivate,
    TurtleFlee(TurtleFlee),
}

/// The bodies of one graph, by state name (a graph's names are unique: `Bodies::build` checks).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bodies {
    pub by_name: Vec<(String, Body)>,
}

fn name(r: &Rec, k: &str) -> Option<String> {
    r.pre.get(&format!("{k}.name")).and_then(Value::as_str).map(str::to_owned)
}

fn names(r: &Rec, k: &str) -> Vec<String> {
    match r.pre.get(&format!("{k}.*.name")) {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

fn pair(r: &Rec, k: &str, d: [f32; 2]) -> [f32; 2] {
    let a = r.pre.get(k).and_then(Value::as_array);
    let at = |i: usize| a.and_then(|a| f32_hex(a.get(i)?)).unwrap_or(d[i]);
    [at(0), at(1)]
}

/// `State_PlayAnimation` (`rm` false: `Animation` is a clip) / `State_PlayAnimationRM` (a
/// `RootMotionData`).
fn play(r: &Rec, rm: bool) -> PlayAnimation {
    PlayAnimation { base: base(r), animation: name(r, "Animation"), rm }
}

fn base(r: &Rec) -> PlayBase {
    PlayBase { face_target: flag(r, "FaceTarget", false), anim_state: None }
}

fn circle_dynamic(r: &Rec) -> CircleDynamic {
    let d = CircleDynamic::default();
    CircleDynamic {
        min_speed: int(r, "minSpeed", i64::from(d.min_speed)) as i32,
        max_speed: int(r, "maxSpeed", i64::from(d.max_speed)) as i32,
        distance_speed_range: pair(r, "distanceSpeedRange", d.distance_speed_range),
        angle_range: pair(r, "angleRange", d.angle_range),
        angle_duration_range: pair(r, "angleDurationRange", d.angle_duration_range),
        burst_duration_range: pair(r, "burstDurationRange", d.burst_duration_range),
        burst_cooldown_range: pair(r, "burstCooldownRange", d.burst_cooldown_range),
        ..d
    }
}

fn attack(r: &Rec) -> Attack {
    let mut a = Attack::new(play(r, true));
    a.damage = f(r, "Damage", a.damage);
    a.delay = f(r, "Delay", a.delay);
    a.damage_type = int(r, "DamageType", i64::from(BITE)) as i32;
    a.align_to_target = flag(r, "AlignToTarget", a.align_to_target);
    a
}

fn tracking(r: &Rec) -> AttackWithTracking {
    let mut a = AttackWithTracking::new(play(r, true));
    a.damage_type = int(r, "DamageType", i64::from(BITE)) as i32;
    a.damage_delay = f(r, "damageDelay", a.damage_delay);
    a.damage = f(r, "damage", a.damage);
    a.force_scale = f(r, "forceScale", a.force_scale);
    a.tracking_speed = f(r, "trackingSpeed", a.tracking_speed);
    a.tracking_duration = f(r, "trackingDuration", a.tracking_duration);
    a.radius = f(r, "radius", a.radius);
    a.does_strafe_dodge = flag(r, "doesStrafeDodge", a.does_strafe_dodge);
    a
}

fn croc_turn(r: &Rec) -> CrocTurn {
    CrocTurn { play: play(r, true), turn90_l: name(r, "turn90L"), turn90_r: name(r, "turn90R"), turn180: name(r, "turn180") }
}

fn hurt(r: &Rec) -> Hurt {
    let mut h = Hurt::new(play(r, true));
    h.strong_hit_l = name(r, "StrongHitL");
    h.strong_hit_r = name(r, "StrongHitR");
    h.weak_hit = name(r, "WeakHit");
    h.stagger_ratio = f(r, "StaggerRatio", h.stagger_ratio);
    h
}

fn anim_loop(r: &Rec) -> PlayAnimLoop {
    let d = PlayAnimLoop::default();
    PlayAnimLoop {
        base: base(r),
        start: name(r, "Start"),
        looping: name(r, "Loop"),
        stop: name(r, "Stop"),
        min_duration: f(r, "MinDuration", d.min_duration),
        max_duration: f(r, "MaxDuration", d.max_duration),
        handover_fraction: f(r, "handoverFraction", d.handover_fraction),
        duration: 0.0,
    }
}

fn attack_unreachable(r: &Rec) -> AttackUnreachable {
    let d = AttackUnreachable::default();
    AttackUnreachable {
        pre_jump_end: f(r, "preJumpEnd", d.pre_jump_end),
        jump_end: f(r, "jumpEnd", d.jump_end),
        attack_end: f(r, "attackEnd", d.attack_end),
        jump_back_end: f(r, "jumpBackEnd", d.jump_back_end),
        post_jump_back_end: f(r, "postJumpBackEnd", d.post_jump_back_end),
        clip: name(r, "animClip.inPlaceAnimation"),
        anim_clip: name(r, "animClip"),
        ..d
    }
}

/// A plain `State_MoveToTarget` (no `State_AnimalChase` off-navmesh sampling).
fn mover(r: &Rec) -> MoveToTarget {
    MoveToTarget { off_navmesh_radius: None, ..move_to(r) }
}

/// A `Vector2` field `k` (an array in the record).
fn v2(r: &Rec, k: &str, d: [f32; 2]) -> [f32; 2] {
    let a = r.pre.get(k).and_then(Value::as_array);
    let at = |n: usize| a.and_then(|a| f32_hex(a.get(n)?)).unwrap_or(d[n]);
    [at(0), at(1)]
}

fn roam_water(r: &Rec) -> RoamWater {
    let d = RoamWater::default();
    RoamWater {
        distance_range: v2(r, "distanceRange", d.distance_range),
        home_radius: f(r, "homeRadius", d.home_radius),
        arrive_distance: f(r, "arriveDistance", d.arrive_distance),
        min_water_depth: f(r, "minWaterDepth", d.min_water_depth),
        target_depth_fraction: f(r, "targetDepthFraction", d.target_depth_fraction),
        depth_jitter_fraction: f(r, "depthJitterFraction", d.depth_jitter_fraction),
        max_attempts: int(r, "maxAttempts", i64::from(d.max_attempts)) as i32,
        leg_timeout: f(r, "legTimeout", d.leg_timeout),
        ..d
    }
}

fn turtle_flee(r: &Rec) -> TurtleFlee {
    let d = TurtleFlee::default();
    TurtleFlee {
        desired_distance: f(r, "desiredDistance", d.desired_distance),
        distance: f(r, "distance", d.distance),
        max_attempts: int(r, "maxAttempts", i64::from(d.max_attempts)) as i32,
        flee_duration: f(r, "fleeDuration", d.flee_duration),
        dive_bias: f(r, "diveBias", d.dive_bias),
        flee_retreat_steps: int(r, "fleeRetreatSteps", i64::from(d.flee_retreat_steps)) as i32,
        ..d
    }
}

/// The body of a state of kind `k`; `r` its record (an empty one for a code-only state).
pub fn body(k: &Kind, r: &Rec) -> Body {
    match *k {
        Kind::PlayAnimationRM | Kind::Growl | Kind::Intimidated => Body::Play(play(r, true)),
        Kind::Howl | Kind::Bark => Body::Play(play(r, false)),
        Kind::PlayRandomAnimation => Body::Random(PlayRandom { base: base(r), animations: names(r, "animations") }),
        Kind::PlayAnimLoop => Body::Loop(anim_loop(r)),
        Kind::Roam => Body::Roam(roam(r)),
        Kind::CircleDynamic | Kind::ApproachFire => Body::Dynamic(circle_dynamic(r)),
        Kind::Circle { radius, gait } => {
            let d = Circle::default();
            let radius = radius.unwrap_or_else(|| f(r, "radius", d.radius));
            let speed = gait.unwrap_or_else(|| int(r, "speed", i64::from(d.speed)) as i32);
            Body::Circle(Circle { radius, speed, ..d })
        }
        Kind::MoveToTarget { gait, deceleration } => {
            let mut m = mover(r);
            m.gait = gait.unwrap_or(m.gait);
            m.deceleration = deceleration.unwrap_or(m.deceleration);
            Body::Move(m)
        }
        Kind::Attack => Body::Attack(attack(r)),
        Kind::WolfHurt => Body::Hurt(hurt(r)),
        Kind::Flee { distance, desired } => {
            let mut fl = flee(r);
            fl.distance = distance.unwrap_or(fl.distance);
            fl.desired_distance = desired.unwrap_or(fl.desired_distance);
            Body::Flee(fl)
        }
        Kind::FleeFire => Body::FleeFire(FleeFire::new(flee(r))),
        Kind::Dead => Body::Dead(dead(r)),
        Kind::ApproachFood => Body::ApproachFood(ApproachFood { base: mover(r) }),
        Kind::EatFood => Body::EatFood(EatFood { clip: clips(r, "Animation").pop(), anim: None }),
        Kind::MoveToLastReachable { gait } => Body::Reachable(MoveToLastReachable { base: plain(gait), destination: [0.0; 3], lock: None }),
        Kind::AttackUnreachable => Body::Unreachable(attack_unreachable(r)),
        Kind::AttackWithTracking => Body::Tracking(tracking(r)),
        Kind::CrocCharge => Body::Charge(CrocCharge::default()),
        Kind::CrocIntimidate => Body::Intimidate(CrocIntimidate::default()),
        Kind::CrocTurn => Body::Turn(croc_turn(r)),
        Kind::Drift => Body::Drift(Drift { duration: v2(r, "driftDurationRange", Drift::default().duration), ..Drift::default() }),
        Kind::RoamWater => Body::RoamWater(roam_water(r)),
        Kind::Deactivate => Body::Deactivate,
        Kind::TurtleFlee => Body::TurtleFlee(turtle_flee(r)),
        _ => Body::None,
    }
}

impl Bodies {
    /// Every state's body: `states` = (name, kind) in graph order, `rec` = a state's record by name.
    pub fn build<'a>(states: impl IntoIterator<Item = (&'a str, &'a Kind)>, rec: impl Fn(&str) -> Option<&'a Rec>) -> Self {
        let empty = Rec::default();
        let mut by_name: Vec<(String, Body)> = Vec::new();
        for (n, k) in states {
            assert!(by_name.iter().all(|b| b.0 != n), "predator graph state names are unique: {n}");
            by_name.push((n.to_owned(), body(k, rec(n).unwrap_or(&empty))));
        }
        Self { by_name }
    }

    /// Sets the `Roam` body's home (`State_Roam.spawnPosition`) of an animal that roamed before
    /// ours runs it (a replay's mid-life restore).
    pub fn set_roam_home(&mut self, home: crate::math::V3) {
        if let Some(Body::Roam(r)) = self.get_mut("Roam") {
            r.spawn = Some(home);
        }
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Body> {
        self.by_name.iter_mut().find(|b| b.0 == name).map(|b| &mut b.1)
    }
}

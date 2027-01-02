//! `State_ScientistRush` (over `State_MoveToTarget`): straight to where the target should be by now, and the
//! nearest ally told to come along (`NpcPushHelper`).

use super::Voiceline;
use super::target::{Payload, TargetEnv};
use crate::animal::env::Gait;
use crate::fsm::Status;
use crate::math::{self, V3};

/// `CoordinatePush`'s `maxDistance`.
pub const PARTNER_RANGE: f32 = 50.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Rush {
    pub speed: Gait,
    /// Shoots on at a target out of sight, where it should be.
    pub suppressive: bool,
}

impl Default for Rush {
    fn default() -> Self {
        Self { speed: 5, suppressive: false }
    }
}

/// An ally the senses know.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ally {
    pub id: u64,
    pub position: V3,
    pub same_zone: bool,
}

impl Rush {
    /// port: Rust.Ai.Gen2.State_ScientistRush.OnStateEnter
    pub fn enter(&self, env: &mut impl TargetEnv, assist: &Payload) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ScientistRush.OnStateEnter");
        env.set_only_shoot_if_visible(!self.suppressive);
        if let (Some(target), Some(at)) = (assist.entity, assist.position) {
            env.simulate_sighting(target, at);
            env.set_target(target);
        } else {
            coordinate_push(env);
        }
        if let Some(target) = assist.entity {
            env.set_target(target);
        }
        env.reset_path();
        self.advance(env)
    }

    /// port: Rust.Ai.Gen2.State_ScientistRush.OnStateUpdate
    pub fn update(&self, env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ScientistRush.OnStateUpdate");
        if self.suppressive
            && let Some(lkp) = env.target_lkp(true, true, true)
        {
            let eye = env.eye_position();
            let clear = !env.line_occluded(eye, lkp);
            env.set_override_direction(clear.then(|| math::normalized(math::sub(lkp, eye))));
            env.set_only_shoot_if_visible(clear);
        }
        if env.has_path() { self.advance(env) } else { Status::SUCCESS }
    }

    /// port: Rust.Ai.Gen2.State_ScientistRush.OnStateExit
    pub fn exit(env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ScientistRush.OnStateExit");
        let at = env.owner_position();
        if !env.in_zone(at) {
            env.abandon_zone();
        }
        env.set_only_shoot_if_visible(true);
        env.set_override_direction(None);
        env.reset_path();
    }

    fn advance(&self, env: &mut impl TargetEnv) -> Status {
        match destination(env) {
            Some(d) if env.set_destination(d, true, self.speed) => Status::NONE,
            _ => Status::FAILURE,
        }
    }
}

/// port: Rust.Ai.Gen2.State_ScientistRush.GetMoveDestination
fn destination(env: &mut impl TargetEnv) -> Option<V3> {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ScientistRush.GetMoveDestination");
    let lkp = env.target_lkp(false, true, true)?;
    let at = env.world_to_nav(lkp);
    let spot = nearest_ground(at, |p, max| env.sample_position(p, max))?;
    let world = env.nav_to_world(spot);
    (!env.in_water(world)).then_some(spot)
}

/// The navmesh's nearest spot, looked for farther away when there is none close by.
pub fn nearest_ground(at: V3, mut sample: impl FnMut(V3, f32) -> Option<V3>) -> Option<V3> {
    sample(at, 3.5).or_else(|| sample(at, 20.0))
}

/// port: Rust.Ai.Gen2.NpcPushHelper.CoordinatePush
fn coordinate_push(env: &mut impl TargetEnv) {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.NpcPushHelper.CoordinatePush");
    let Some(target) = env.find_target() else { return };
    let Some(lkp) = env.target_lkp(false, false, true) else { return };
    let at = env.owner_position();
    let allies = env.perceived_allies();
    if let Some(partner) = best_partner(at, &allies, PARTNER_RANGE)
        && env.trigger_rush(partner, Payload { position: Some(lkp), entity: Some(target), ..Payload::default() })
    {
        env.bark(Voiceline::Push);
    }
}

/// port: Rust.Ai.Gen2.NpcPushHelper.FindBestPartner
/// The nearest ally of the same zone, else the nearest.
pub fn best_partner(at: V3, allies: &[Ally], max_distance: f32) -> Option<u64> {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.NpcPushHelper.FindBestPartner");
    let (mut any, mut same) = ((f32::MAX, None), (f32::MAX, None));
    for a in allies {
        let d = distance_with_exaggerated_y(at, a.position);
        if d > max_distance {
            continue;
        }
        if d < any.0 {
            any = (d, Some(a.id));
        }
        if a.same_zone && d < same.0 {
            same = (d, Some(a.id));
        }
    }
    same.1.or(any.1)
}

/// port: Rust.Ai.Gen2.NpcPushHelper.DistanceWithExaggeratedY
fn distance_with_exaggerated_y(a: V3, b: V3) -> f32 {
    let up = f64::from((f64::from(a[1]) - f64::from(b[1])) as f32).abs();
    (f64::from(math::distance_xz(a, b)) + up * 6.0) as f32
}

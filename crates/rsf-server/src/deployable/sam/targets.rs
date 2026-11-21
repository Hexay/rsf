//! `SamSite.ISamSiteTarget`: the server list (added in BaseEntity.ServerInit, removed in
//! DoServerDestroy: List order), `MLRSRocket.serverList`, and each class's members.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::deployable::ctx;

/// Which `SamSite` static a target's `SAMTargetType` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Unknown,
    Vehicle,
    Missile,
    Drone,
}

/// `ISamSiteTarget` implementers, most derived first.
const CLASSES: [(&str, TargetKind); 5] = [
    ("MLRSRocket", TargetKind::Missile),
    ("PlayerHelicopter", TargetKind::Vehicle),
    ("HotAirBalloon", TargetKind::Vehicle),
    ("Parachute", TargetKind::Vehicle),
    ("Drone", TargetKind::Drone),
];

/// `ISamSiteTarget.serverList` and `MLRSRocket.serverList`.
#[derive(Resource, Debug, Default)]
pub struct Targets {
    pub all: Vec<Entity>,
    pub rockets: Vec<Entity>,
}

/// `SAMTargetType` of an `ISamSiteTarget` (None: not one).
pub fn kind(world: &World, e: Entity) -> Option<TargetKind> {
    CLASSES.iter().find(|(c, _)| ctx::is(world, e, c)).map(|&(_, k)| k)
}

/// BaseEntity.ServerInit's `serverList.Add`, and MLRSRocket.ServerInit's.
pub fn server_init(world: &mut World, e: Entity) {
    let Some(k) = kind(world, e) else { return };
    let mut t = world.get_resource_or_init::<Targets>();
    t.all.push(e);
    if k == TargetKind::Missile {
        t.rockets.push(e);
    }
}

/// DoServerDestroy's `serverList.Remove` (both lists).
pub fn on_kill(world: &mut World, e: Entity) {
    if let Some(mut t) = world.get_resource_mut::<Targets>() {
        if let Some(i) = t.all.iter().position(|&x| x == e) {
            t.all.remove(i);
        }
        if let Some(i) = t.rockets.iter().position(|&x| x == e) {
            t.rockets.remove(i);
        }
    }
}

/// port: MLRSRocket.IsValidSAMTarget
/// port: PlayerHelicopter.IsValidSAMTarget
/// TODO: HotAirBalloon/Drone/Parachute.IsValidSAMTarget: their shape is here, their reads are
/// below (not-a-target until then); a helicopter's sleep: [`body_awake`].
#[crate::probe::hit]
pub fn is_valid_sam_target(world: &World, e: Entity, static_respawn: bool) -> bool {
    let safe = || crate::world::safe_zone_trigger::in_safe_zone(world, e);
    match kind(world, e) {
        Some(TargetKind::Missile) => !static_respawn,
        Some(TargetKind::Vehicle) if ctx::is(world, e, "Parachute") => mount_time(world, e).is_some_and(|t| t > 1.0) && !safe(),
        Some(TargetKind::Vehicle) => {
            if !body_awake(world, e).unwrap_or(false) {
                return false;
            }
            let inflated = !ctx::is(world, e, "HotAirBalloon") || fully_inflated(world, e).unwrap_or(false);
            if static_respawn {
                return inflated;
            }
            inflated && !safe()
        }
        Some(TargetKind::Drone) => drone_targetable(world, e).unwrap_or(false),
        Some(TargetKind::Unknown) | None => false,
    }
}

// TODO: state ours does not model yet (research/io-handover.md § io13 fix-io15b gap (a)); `None`
// leaves the class untargeted, never guessed.

/// `!rigidBody.IsSleeping() && !rigidBody.isKinematic`. Kinematic = `IsTransferProtected()`
/// (PlayerHelicopter/HotAirBalloon.OnFlagsChanged; a cargo ship's SetToKinematic is not ported);
/// sleep: a replay's pins (`track_pins::body_sleeping`), else the model's wake half
/// (`rsf_vehicle::body_sleep`: the Engine's, or a pinned body's `engine::pinned_wake`).
fn body_awake(world: &World, e: Entity) -> Option<bool> {
    if crate::base::flags::has(world, e, crate::base::flags::PROTECTED) {
        return Some(false);
    }
    let sleeping = crate::vehicle::track_pins::body_sleeping(world, e)
        .or_else(|| world.get::<crate::vehicle::engine::Engine>(e)?.0.heli.body.is_sleeping())
        .or_else(|| crate::vehicle::engine::pinned_wake::is_sleeping(world, e));
    sleeping.map(|s| !s)
}

/// `HotAirBalloon.IsFullyInflated` (`inflationLevel >= 1`): not ported.
fn fully_inflated(_world: &World, _e: Entity) -> Option<bool> {
    None
}

/// `Parachute.mountTime` (TimeSince the mount): Parachute is not ported.
fn mount_time(_world: &World, _e: Entity) -> Option<f32> {
    None
}

/// Drone's rest: `!disableSamTargeting && IsBeingControlled && !isGrounded && IsHostile()`
/// (drone remote control is not ported).
fn drone_targetable(_world: &World, _e: Entity) -> Option<bool> {
    None
}

/// `ISamSiteTarget.CenterPoint` (BaseEntity's).
pub fn center_point(world: &World, e: Entity) -> Vec3 {
    crate::entity::bounds::center_point(world, e)
}

/// `ISamSiteTarget.GetWorldVelocity` (BaseEntity's): see [`super::velocity`].
pub fn world_velocity(world: &World, e: Entity) -> Vec3 {
    super::velocity::world_velocity(world, e)
}

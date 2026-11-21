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

/// `ISamSiteTarget.IsValidSAMTarget`, dispatched per class. An input ours can't know (`None`)
/// leaves the class untargeted, never guessed.
pub fn is_valid_sam_target(world: &World, e: Entity, static_respawn: bool) -> bool {
    match kind(world, e) {
        Some(TargetKind::Missile) => rocket_valid(world, e, static_respawn),
        Some(TargetKind::Vehicle) if ctx::is(world, e, "Parachute") => parachute_valid(world, e, static_respawn),
        Some(TargetKind::Vehicle) if ctx::is(world, e, "HotAirBalloon") => balloon_valid(world, e, static_respawn),
        Some(TargetKind::Vehicle) => heli_valid(world, e, static_respawn),
        Some(TargetKind::Drone) => drone_valid(world, e, static_respawn),
        Some(TargetKind::Unknown) | None => false,
    }
}

fn safe(world: &World, e: Entity) -> bool {
    crate::world::safe_zone_trigger::in_safe_zone(world, e)
}

/// port: MLRSRocket.IsValidSAMTarget
#[crate::probe::hit]
pub fn rocket_valid(_world: &World, _e: Entity, static_respawn: bool) -> bool {
    !static_respawn
}

/// port: PlayerHelicopter.IsValidSAMTarget
#[crate::probe::hit]
pub fn heli_valid(world: &World, e: Entity, static_respawn: bool) -> bool {
    body_awake(world, e).unwrap_or(false) && (static_respawn || !safe(world, e))
}

/// port: HotAirBalloon.IsValidSAMTarget — inflated, FixedUpdate's lift `AddForceAtPosition` wakes
/// the body every step: only kinematic stops it.
#[crate::probe::hit]
pub fn balloon_valid(world: &World, e: Entity, static_respawn: bool) -> bool {
    !protected(world, e) && fully_inflated(world, e) && (static_respawn || !safe(world, e))
}

/// port: Parachute.IsValidSAMTarget
#[crate::probe::hit]
pub fn parachute_valid(world: &World, e: Entity, _static_respawn: bool) -> bool {
    crate::vehicle::parachute::mount_time(world, e) > 1.0 && !safe(world, e)
}

/// port: Drone.IsValidSAMTarget
#[crate::probe::hit]
pub fn drone_valid(world: &World, e: Entity, _static_respawn: bool) -> bool {
    drone_targetable(world, e).unwrap_or(false)
}

/// `rigidBody.isKinematic` = `IsTransferProtected()` (PlayerHelicopter/HotAirBalloon.OnFlagsChanged;
/// a cargo ship's SetToKinematic is not ported).
fn protected(world: &World, e: Entity) -> bool {
    crate::base::flags::has(world, e, crate::base::flags::PROTECTED)
}

/// `!rigidBody.IsSleeping() && !rigidBody.isKinematic`; sleep: a window's tapped sleep
/// (`track_pins::tapped_sleeping`), then a replay's Reserved7 pins (`track_pins::body_sleeping`),
/// else the model's wake half (`rsf_vehicle::body_sleep`: the Engine's, or a pinned body's
/// `engine::pinned_wake`).
fn body_awake(world: &World, e: Entity) -> Option<bool> {
    if protected(world, e) {
        return Some(false);
    }
    let sleeping = crate::vehicle::track_pins::tapped_sleeping(world, e)
        .or_else(|| crate::vehicle::track_pins::body_sleeping(world, e))
        .or_else(|| world.get::<crate::vehicle::engine::Engine>(e)?.0.heli.body.is_sleeping())
        .or_else(|| crate::vehicle::engine::pinned_wake::is_sleeping(world, e));
    sleeping.map(|s| !s)
}

/// `HotAirBalloon.IsFullyInflated`: `Reserved2`, which FixedUpdate sets to `inflationLevel >= 1`
/// on every change (`rsf_vehicle::balloon::inflate`) and saves with it.
fn fully_inflated(world: &World, e: Entity) -> bool {
    crate::base::flags::has(world, e, crate::base::flags::RESERVED2)
}

/// Drone's rest: `!disableSamTargeting && IsBeingControlled && !isGrounded && IsHostile()`.
/// Uncontrolled (`ViewerCount > 0 && ControllingViewerId`): false whatever the rest. Controlled:
/// `isGrounded` is a body SweepTest on the flown pose (force sim), so unknown.
fn drone_targetable(world: &World, e: Entity) -> Option<bool> {
    let controlled = world.get::<crate::deployable::electric::cctv_view::Viewers>(e).is_some_and(|v| v.count > 0 && v.controller.is_some());
    (!controlled).then_some(false)
}

/// `ISamSiteTarget.CenterPoint` (BaseEntity's).
pub fn center_point(world: &World, e: Entity) -> Vec3 {
    crate::entity::bounds::center_point(world, e)
}

/// `ISamSiteTarget.GetWorldVelocity` (BaseEntity's): see [`super::velocity`].
pub fn world_velocity(world: &World, e: Entity) -> Vec3 {
    super::velocity::world_velocity(world, e)
}

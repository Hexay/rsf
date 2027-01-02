//! A gun's owner `Ballista` (`Ballista.OnChildAdded` sets `ballistaOwner`) and the owner's
//! stationary flag, which decides whether its gun turns.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, IN_USE, RESERVED7};
use crate::entity::Networkable;
use rustc_hash::FxHashSet;

use crate::entity::net_cached::{net_cached, of_prefabs, with_query};
use crate::truth::ballista_fields::GunKind;
use crate::vehicle::{Vehicle, mount, prefab, track};

/// Own `net_cached` slot (see its gotcha).
#[derive(PartialEq)]
struct BallistasKey;

pub(super) fn owner(world: &World, e: Entity) -> Option<Entity> {
    super::pose::parent(world, e).filter(|&p| prefab(world, p).is_some_and(|i| i.is("Ballista")))
}

/// `HasOwner()`: the gun is a `Ballista`'s.
pub fn has_owner(world: &World, e: Entity) -> bool {
    owner(world, e).is_some()
}

/// port: BallistaGun.OwnerIsWaterlogged — its Ballista is; a Cannon or Mortar: itself wholly under water.
/// port: Cannon.OwnerIsWaterlogged
#[crate::probe::hit]
pub(super) fn is_waterlogged(world: &World, e: Entity, kind: Option<GunKind>) -> bool {
    if matches!(kind, Some(GunKind::Cannon | GunKind::Mortar)) {
        return crate::vehicle::shore_drift::water_factor(world, e) >= 1.0;
    }
    owner(world, e).is_some_and(|o| crate::vehicle::siege::is_waterlogged(world, o))
}

/// port: BallistaGun.CanRotate — an owned gun while its Ballista is not stationary (`Reserved7`),
/// else while mounted.
#[crate::probe::port(this = e)]
pub(super) fn can_rotate(world: &World, e: Entity) -> bool {
    match owner(world, e) {
        Some(o) => !flags::has(world, o, RESERVED7),
        None => mount::mounted_on(world, e).is_some(),
    }
}

/// port: BaseVehicle.VehicleFixedUpdate's `Reserved7 = DetermineIfStationary()`
/// (`rigidBody.IsSleeping() && !AnyMounted()`), for Ballistas only: a replay pins other vehicles'
/// flips (`track_pins::StationaryPins`). No rigidbody here: asleep = no pinned move within
/// `track::MOVING_WINDOW`. Gotcha: vanilla's fresh body is awake for its first moments (kinematic
/// for 1 s, then woken); ours is stationary from its first frame.
#[crate::probe::hit]
pub(super) fn update_stationary(world: &mut World) {
    let set = net_cached(world, BallistasKey, |world| {
        of_prefabs(world, |i| i.is("Ballista")).into_iter().map(|(_, e)| e).collect::<FxHashSet<Entity>>()
    });
    if set.is_empty() {
        return;
    }
    let moving = track::moving(world);
    // The set is cached, the order is the query's now (a cached list's order goes stale).
    let ballistas: Vec<(Entity, bool)> = with_query::<(Entity, &Networkable), With<Vehicle>, _>(world, |q, world| {
        q.iter(world).filter(|(e, _)| set.contains(e)).map(|(e, n)| (e, moving.contains(&n.id))).collect()
    });
    for (e, moved) in ballistas {
        // a PhysX body's: engine::siege::fixed_update
        if body_velocity(world, e).is_none() {
            let still = !moved && !flags::has(world, e, IN_USE);
            flags::set(world, e, RESERVED7, still);
        }
        vehicle_fixed_update(world, e);
    }
}

/// Speed past which a Ballista throws its riders off.
const MAX_MOUNTED_SPEED: f32 = 5.0;

/// port: Ballista.VehicleFixedUpdate — `DismountAllPlayers` above 5 m/s or while `IsFlipping`.
/// Without a PhysX body the speed is the pinned track's (at rest without one) and `IsFlipping`'s angular
/// velocity 0. `RotateDismountPositions` is not ported (the dismount points come from the pins).
#[crate::probe::hit]
fn vehicle_fixed_update(world: &mut World, e: Entity) {
    let velocity = body_velocity(world, e).map(|(v, _)| v).or_else(|| world.get::<track::Track>(e)?.velocity());
    let speed = velocity.map_or(0.0, crate::math::unity::magnitude);
    if speed > MAX_MOUNTED_SPEED || is_flipping(world, e) {
        crate::vehicle::boat_load::dismount_all_players(world, e);
    }
}

/// port: BaseVehicle.IsFlipping — not once flipped; else angular velocity x or z > 0.5, or `Dot(up, transform.up) <= 0.4`.
#[crate::probe::hit]
fn is_flipping(world: &World, e: Entity) -> bool {
    if crate::vehicle::base_vehicle::is_flipped(world, e) {
        return false;
    }
    let spinning = body_velocity(world, e).is_some_and(|(_, w)| w.x > 0.5 || w.z > 0.5);
    let (_, q) = crate::entity::bounds::world_frame(world, e);
    spinning || q.rotate(rsf_physics::v3(0.0, 1.0, 0.0)).y <= 0.4
}

/// `rigidBody.linearVelocity` and `angularVelocity` of a body the PhysX scene holds.
#[cfg(feature = "physx")]
fn body_velocity(world: &World, e: Entity) -> Option<(rsf_physics::Vec3, rsf_physics::Vec3)> {
    let st = crate::item_physics::physx::cars::state(world, e)?;
    let v = |a: [f32; 3]| rsf_physics::v3(a[0], a[1], a[2]);
    Some((v(st.v), v(st.w)))
}

#[cfg(not(feature = "physx"))]
fn body_velocity(_: &World, _: Entity) -> Option<(rsf_physics::Vec3, rsf_physics::Vec3)> {
    None
}

//! A gun's owner `Ballista` (`Ballista.OnChildAdded` sets `ballistaOwner`) and the owner's
//! stationary flag, which decides whether its gun turns.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, IN_USE, RESERVED7};
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::truth::Prefabs;
use crate::vehicle::{Vehicle, mount, prefab, track};

pub(super) fn owner(world: &World, e: Entity) -> Option<Entity> {
    super::pose::parent(world, e).filter(|&p| prefab(world, p).is_some_and(|i| i.is("Ballista")))
}

/// `HasOwner()`: the gun is a `Ballista`'s.
pub fn has_owner(world: &World, e: Entity) -> bool {
    owner(world, e).is_some()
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
    let moving = track::moving(world);
    let ballistas: Vec<(Entity, bool)> = with_query::<(Entity, &Networkable), With<Vehicle>, _>(world, |q, world| {
        let prefabs = world.get_resource::<Prefabs>();
        q.iter(world)
            .filter(|(_, n)| prefabs.and_then(|p| p.get(n.prefab_id)).is_some_and(|i| i.is("Ballista")))
            .map(|(e, n)| (e, moving.contains(&n.id)))
            .collect()
    });
    for (e, moved) in ballistas {
        let still = !moved && !flags::has(world, e, IN_USE);
        flags::set(world, e, RESERVED7, still);
    }
}

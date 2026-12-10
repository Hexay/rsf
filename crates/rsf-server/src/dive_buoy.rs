//! `DiveSiteBuoy` (a dive site's marker buoy): `InvokeRandomized(CheckForNearbyPlayers, 0, 10, 5)`
//! from ServerInit, which runs UpdateMovement every frame while a player is within 128 m.
//! TODO(exact): UpdateMovement's bob/spin (cadence only; `RotationRate` isn't in truth) and the
//! position tick it toggles (no `PositionTickRate` for a non-`syncPosition` prefab).

use bevy_ecs::prelude::*;

use crate::deployable::small::junk_port::{self, BuoyEffect};
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized, is_invoking};
use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

pub const CHECK: &str = "DiveSiteBuoy.CheckForNearbyPlayers";
const UPDATE: &str = "DiveSiteBuoy.UpdateMovement";

fn buoy(world: &World, e: Entity) -> junk_port::DiveSiteBuoy {
    junk_port::DiveSiteBuoy { update_cull_range: 128.0, rotation_rate: rsf_physics::v3(0.0, 0.0, 0.0), initial_spawn_range: 32.0, updating: is_invoking(world, e, UPDATE) }
}

fn is_buoy(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).is_some_and(|n| world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|i| i.is("DiveSiteBuoy")))
}

fn has_close(world: &World, e: Entity) -> impl Fn(f32) -> bool + '_ {
    let at = world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
    move |r| crate::entity::close_connections::has_close_connections(world, at, r)
}

/// port: DiveSiteBuoy.ServerInit (a restored buoy's invoke comes from the start list: no handler
/// exists at load).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !is_buoy(world, e) {
        return;
    }
    let effects = junk_port::buoy_server_init(&buoy(world, e), has_close(world, e));
    for fx in effects {
        if let BuoyEffect::InvokeRandomizedCheck { delay, repeat, random } = fx {
            invoke_randomized(world, e, CHECK, delay, repeat, random);
        }
    }
}

/// port: DiveSiteBuoy.CheckForNearbyPlayers — the invoke side.
#[crate::probe::hit]
pub fn check_for_nearby_players(world: &mut World, e: Entity) {
    let mut b = buoy(world, e);
    let effects = junk_port::buoy_check_for_nearby_players(&mut b, has_close(world, e));
    for fx in effects {
        match fx {
            BuoyEffect::InvokeRepeatingUpdate => invoke_randomized(world, e, UPDATE, 0.0, 0.0, 0.0),
            BuoyEffect::CancelUpdate => cancel_invoke(world, e, UPDATE),
            _ => {}
        }
    }
}

//! `DiveSiteBuoy` (a dive site's marker buoy): `InvokeRandomized(CheckForNearbyPlayers, 0, 10, 5)`
//! from ServerInit; while a player is within 128 m it rides the waves, turns and sends where it is.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::children::parenting;
use crate::deployable::ctx;
use crate::deployable::small::junk_port::{self, BuoyEffect};
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized, is_invoking};
use crate::entity::{Transform, bounds, root_pose};
use crate::item_physics::{live_water, net_position};
use crate::math::unity::transform;

pub const CHECK: &str = "DiveSiteBuoy.CheckForNearbyPlayers";
pub const UPDATE: &str = "DiveSiteBuoy.UpdateMovement";

fn buoy(world: &World, e: Entity) -> junk_port::DiveSiteBuoy {
    let fields = ctx::prefab(world, e).and_then(|p| p.io.as_ref());
    let number = |v: Option<&serde_json::Value>| v.and_then(serde_json::Value::as_f64).map(|v| v as f32);
    let field = |name: &str, default: f32| number(fields.and_then(|f| f.get(name))).unwrap_or(default);
    let rate = |axis: &str| number(fields.and_then(|f| f.get("RotationRate")?.get(axis))).unwrap_or(0.0);
    junk_port::DiveSiteBuoy {
        update_cull_range: field("UpdateCullRange", 128.0),
        rotation_rate: rsf_physics::v3(rate("x"), rate("y"), rate("z")),
        initial_spawn_range: field("InitialSpawnRange", 32.0),
        updating: is_invoking(world, e, UPDATE),
    }
}

/// `transform.position`.
fn position(world: &World, e: Entity) -> PVec3 {
    let own = || world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    parenting::world_pose(world, e).map_or_else(own, |p| p.0)
}

fn has_close(world: &World, e: Entity) -> impl Fn(f32) -> bool + '_ {
    let at = position(world, e).into();
    move |r| crate::entity::close_connections::has_close_connections(world, at, r)
}

/// port: DiveSiteBuoy.ServerInit (a restored buoy's invoke comes from the start list: no handler
/// exists at load).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "DiveSiteBuoy") {
        return;
    }
    let effects = junk_port::buoy_server_init(&buoy(world, e), has_close(world, e));
    apply(world, e, effects);
}

/// port: DiveSiteBuoy.CheckForNearbyPlayers
#[crate::probe::hit]
pub fn check_for_nearby_players(world: &mut World, e: Entity) {
    let mut b = buoy(world, e);
    let effects = junk_port::buoy_check_for_nearby_players(&mut b, has_close(world, e));
    apply(world, e, effects);
}

fn apply(world: &mut World, e: Entity, effects: Vec<BuoyEffect>) {
    for fx in effects {
        match fx {
            BuoyEffect::UpdateMovement => update_movement(world, e),
            BuoyEffect::InvokeRandomizedCheck { delay, repeat, random } => invoke_randomized(world, e, CHECK, delay, repeat, random),
            BuoyEffect::InvokeRepeatingUpdate => invoke_randomized(world, e, UPDATE, 0.0, 0.0, 0.0),
            BuoyEffect::CancelUpdate => cancel_invoke(world, e, UPDATE),
            BuoyEffect::ToggleNetworkPositionTick(on) => net_position::toggle(world, e, on),
        }
    }
}

/// port: DiveSiteBuoy.UpdateMovement
#[crate::probe::hit]
pub fn update_movement(world: &mut World, e: Entity) {
    let (pos, rot) = parenting::world_pose(world, e).unwrap_or_else(|| (position(world, e), bounds::transform_rotation(world, e)));
    let surface = live_water::water_info(world, pos, true, false).surface_level;
    let (time, dt) = (crate::determinism::start::time(world), crate::determinism::start::delta(world));
    let (pos, rot) = junk_port::buoy_update_movement(&buoy(world, e), pos, rot, surface, time, dt);
    if parenting::set_world_pose(world, e, pos, rot).is_none() {
        root_pose::write(world, e, pos, transform::store(rot));
    } else {
        crate::entity::colliders::move_colliders(world, e);
    }
    net_position::mark_changed(world, e);
}

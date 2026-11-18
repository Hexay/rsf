//! VendingMachine.UpdateDronePrediction: Reserved3 (DroneAccessible), at ServerInit and on
//! `OnPhysicsNeighbourChanged`.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, v3};

use super::vending::Vending;
use super::vending_env::with_machine;
use super::{Timer, timer};
use crate::base::flags::RESERVED3;
use crate::deployable::ctx;
use crate::entity::bounds::{position, rotation_of};
use crate::physics::Physics;

/// CobaltDeliveryDroneConfig (bundles of 26139947; every machine prefab with a config has it).
const OFFSET: [f32; 3] = [0.0, 1.0, 1.0];
const MAX_DISTANCE: f32 = 1.0;
const TEST_HEIGHT: f32 = 200.0;
const HALF: f32 = 0.5;
const LAYERS: i32 = 27_328_769;

/// `predictionConfig` is set on the prefab (truth entities.json; null for the travelling vendor
/// and the invisible / rentable shopkeepers).
fn has_config(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e)
        .and_then(|p| p.io.as_ref()?.get("predictionConfig").map(|v| v.is_string()))
        .unwrap_or(false)
}

/// port: DeliveryDroneConfig.IsVendingMachineAccessible — a box cast `testHeight` straight down
/// onto the point must hit nothing, and the machine must see the point.
#[crate::probe::hit]
fn accessible(world: &World, e: Entity, local: [f32; 3]) -> bool {
    let Some(p) = position(world, e) else { return false };
    let rotation = rotation_of(world, e);
    let point = p + rotation.rotate(v3(local[0], local[1], local[2]));
    let from = point + v3(0.0, TEST_HEIGHT, 0.0);
    let half = v3(HALF, HALF, HALF);
    let down = v3(0.0, -1.0, 0.0);
    let phys = &world.resource::<Physics>().world;
    if phys.box_cast(from, half, down, rotation, TEST_HEIGHT, &QueryFilter::mask(LAYERS)).is_some() {
        return false;
    }
    crate::entity::guards::is_visible_from(world, e, point, 2.0)
}

/// port: VendingMachine.UpdateDronePrediction (checkForUpdate false: ServerInit) — the DroneAccessible flag.
#[crate::probe::hit]
pub fn drone_accessible(world: &World, e: Entity) -> bool {
    if !has_config(world, e) {
        return false;
    }
    let far = [OFFSET[0], OFFSET[1], OFFSET[2] + MAX_DISTANCE];
    accessible(world, e, OFFSET) || accessible(world, e, far)
}

/// port: VendingMachine.OnPhysicsNeighbourChanged — `UpdateDronePrediction(checkForUpdate: true)`:
/// a changed flag re-invokes `FullUpdate` in 0.2 s.
#[crate::probe::hit]
pub fn on_physics_neighbour_changed(world: &mut World, e: Entity) {
    if world.get::<Vending>(e).is_none() || !has_config(world, e) {
        return;
    }
    let now = drone_accessible(world, e);
    let was = ctx::flags(world, e) & RESERVED3 != 0;
    with_machine(world, e, |_, m| m.set(RESERVED3, now));
    if was != now {
        ctx::cancel(world, e, timer(Timer::FullUpdate));
        ctx::invoke(world, e, timer(Timer::FullUpdate), 0.2);
    }
}

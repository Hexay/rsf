//! VendingMachine.UpdateDronePrediction at ServerInit: Reserved3 (DroneAccessible).

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, v3};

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
    crate::deployable::ctx::prefab(world, e)
        .and_then(|p| p.io.as_ref()?.get("predictionConfig").map(|v| v.is_string()))
        .unwrap_or(false)
}

/// port: DeliveryDroneConfig.IsVendingMachineAccessible — a box dropped `testHeight` straight
/// down onto the point must hit nothing, and the machine must see the point. The sweep is its
/// swept volume's overlap (the box stays axis-aligned to the machine's yaw).
#[crate::probe::hit]
fn accessible(world: &World, e: Entity, local: [f32; 3]) -> bool {
    let Some(p) = position(world, e) else { return false };
    let rotation = rotation_of(world, e);
    let point = p + rotation.rotate(v3(local[0], local[1], local[2]));
    let center = point + v3(0.0, TEST_HEIGHT * 0.5, 0.0);
    let half = v3(HALF, HALF + TEST_HEIGHT * 0.5, HALF);
    if world.resource::<Physics>().world.check_box(center, half, rotation, &QueryFilter::mask(LAYERS)) {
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

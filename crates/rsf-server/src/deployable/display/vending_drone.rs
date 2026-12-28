//! VendingMachine.UpdateDronePrediction: Reserved3 (DroneAccessible), at ServerInit and on
//! `OnPhysicsNeighbourChanged`.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3, v3};

use super::vending::Vending;
use super::vending_env::with_machine;
use super::{Timer, timer};
use crate::base::flags::RESERVED3;
use crate::deployable::ctx;
use crate::entity::bounds::{position, rotation_of};
use crate::physics::Physics;

const PREDICTION: &str = "predictionConfig";

/// The `predictionConfig` of a machine, or a terminal's or drone's `config` (a DeliveryDroneConfig, scriptables.json).
pub struct DroneConfig {
    pub offset: Vec3,
    pub max_distance: f32,
    pub half: Vec3,
    pub test_height: f32,
    pub layers: i32,
}

/// `None`: the prefab leaves `field` null (`predictionConfig`: the travelling vendor, the invisible /
/// rentable shopkeepers). A set reference scriptables.json can't resolve is a truth bug: panics.
pub fn config(world: &World, e: Entity, field: &str) -> Option<DroneConfig> {
    let p = ctx::prefab(world, e)?;
    let name = p.io.as_ref()?.get(field)?.as_str()?;
    let parse = || {
        let c = world.resource::<crate::truth::Prefabs>().scriptables.get(name)?;
        let f = |k: &str| c.get(k).and_then(serde_json::Value::as_f64).map(|x| x as f32);
        let v = |k: &str| {
            let o = c.get(k)?;
            Some(v3(o.get("x")?.as_f64()? as f32, o.get("y")?.as_f64()? as f32, o.get("z")?.as_f64()? as f32))
        };
        Some(DroneConfig {
            offset: v("vendingMachineOffset")?,
            max_distance: f("maxDistanceFromVendingMachine")?,
            half: v("halfExtents")?,
            test_height: f("testHeight")?,
            layers: c.get("layerMask")?.as_i64()? as i32,
        })
    };
    Some(parse().unwrap_or_else(|| panic!("scriptables.json: no readable DeliveryDroneConfig `{name}`")))
}

/// port: DeliveryDroneConfig.IsVendingMachineAccessible — a box cast `testHeight` straight down
/// onto the point must hit nothing, and the machine must see the point.
#[crate::probe::hit]
pub fn accessible(world: &World, e: Entity, c: &DroneConfig, local: Vec3) -> bool {
    let Some(p) = position(world, e) else { return false };
    let rotation = rotation_of(world, e);
    let point = p + rotation.rotate(local);
    let from = point + v3(0.0, c.test_height, 0.0);
    let down = v3(0.0, -1.0, 0.0);
    let phys = &world.resource::<Physics>().world;
    if phys.box_cast(from, c.half, down, rotation, c.test_height, &QueryFilter::mask(c.layers)).is_some() {
        return false;
    }
    crate::entity::guards::is_visible_from(world, e, point, 2.0)
}

/// port: VendingMachine.UpdateDronePrediction (checkForUpdate false: ServerInit) — the DroneAccessible flag.
#[crate::probe::hit]
pub fn drone_accessible(world: &World, e: Entity) -> bool {
    let Some(c) = config(world, e, PREDICTION) else { return false };
    accessible(world, e, &c, c.offset) || accessible(world, e, &c, c.offset + v3(0.0, 0.0, c.max_distance))
}

/// port: VendingMachine.OnPhysicsNeighbourChanged — `UpdateDronePrediction(checkForUpdate: true)`:
/// a changed flag re-invokes `FullUpdate` in 0.2 s.
#[crate::probe::hit]
pub fn on_physics_neighbour_changed(world: &mut World, e: Entity) {
    if world.get::<Vending>(e).is_none() || config(world, e, PREDICTION).is_none() {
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

//! A fresh `ModularCar`'s rolled preset (`modular_car::PresetModules`, truth vehiclemodules.json
//! `presets`): each module a new entity at its socket, parented to the car, in place of the
//! truth run's template modules.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::conditionals::data::ModuleData;
use super::modular_car::{PresetModules, before_module, set_up_module};
use crate::building::geom::rot;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Transform};

/// Whether `root` spawns a rolled preset: its template modules are then skipped.
pub fn has_preset(world: &World, root: Entity) -> bool {
    world.get::<PresetModules>(root).is_some()
}

/// port: ModularCar.SpawnPreassignedModules' loop — per socket whose module's sockets are free:
/// the item (start health roll), `TryAddModule` → CreatePhysicalModuleEntity at the socket's
/// pose (`SetParent(car, worldPositionStays)`, Spawn), SetUpModule.
#[crate::probe::hit]
pub fn spawn_modules(world: &mut World, car: Entity) {
    let Some(PresetModules(list)) = world.entity_mut(car).take::<PresetModules>() else { return };
    let Some(prefab) = crate::entity::spawn::template_id(world, car) else { return };
    let Some(pos) = world.get::<Transform>(car).map(|t| PVec3::from(t.position)) else { return };
    let car_rot = crate::entity::bounds::rotation_of(world, car);
    let (sockets, sizes): (Vec<PVec3>, Vec<usize>) = {
        let d = world.resource::<ModuleData>();
        let s = d.chassis.get(&prefab).map(|s| s.iter().map(|x| x.position).collect()).unwrap_or_default();
        (s, list.iter().map(|m| m.and_then(|m| d.modules.get(&m)).map_or(1, |x| x.sockets)).collect())
    };
    let mut taken = vec![false; sockets.len()];
    for (i, module) in list.iter().enumerate() {
        let Some(module) = *module else { continue };
        let span = i..i + sizes[i];
        // Inventory.SocketsAreFree(i, socketsTaken)
        if span.end > taken.len() || taken[span.clone()].iter().any(|&t| t) {
            continue;
        }
        let Some(condition) = before_module(world, car, module, Some(i as i32)) else { continue };
        taken[span].iter_mut().for_each(|t| *t = true);
        let stored = crate::entity::bounds::StoredRotation::new(car_rot);
        let at = pos + rot(car_rot, sockets[i]);
        let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
        let Some(m) = crate::entity::spawn::create_entity_scaled(world, module, at.into(), stored.euler, one, stored) else { continue };
        crate::children::parenting::set_parent(world, m, Some(car), 0, true, false);
        world.entity_mut(m).insert(crate::children::SpawnedBy(car));
        super::attached_modules::added(world, car, m);
        if let Some(mut r) = world.get_mut::<Restored>(m) {
            r.0.vehicle_module = Some(Box::new(rsf_proto::generated::protobuf::VehicleModule { socket_index: i as i32 }));
        }
        world.entity_mut(m).insert(NetworkDirty);
        set_up_module(world, m, condition);
    }
    super::modular_car::after_preset(world, car);
}

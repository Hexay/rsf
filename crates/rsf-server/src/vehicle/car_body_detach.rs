//! Shapes leaving a live car body (car_body_live): a destroyed hierarchy's colliders and the hurt triggers'
//! `SetActive` toggles. Each detach is NpShapeManager's swap_remove then one mass round (Unity's OnDisable →
//! UpdateMassDistribution); research/vehicles/car-sim.md § d2 (e), the car-detach capture.

use bevy_ecs::prelude::*;
use rsf_physics::rigid::attach::owner_words;
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::shape_pose::owner;

use super::car_body_live::{car_above, car_body, change_mass, collider_conditionals, data};
use super::engine::Engine;

fn live(world: &World, car: Entity) -> bool {
    world.get::<Engine>(car).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::ModularCar && en.0.car.live_body)
}

/// Writes `body` back without marking it synced: its pose is untouched.
fn put(world: &mut World, car: Entity, body: Body) {
    if let Some(mut en) = world.get_mut::<Engine>(car) {
        en.0.car.body = body;
    }
}

fn round(world: &mut World, car: Entity, body: &mut Body) -> bool {
    match body.update_mass_distribution_com(body.unity_com) {
        Ok(()) => true,
        Err(why) => {
            super::car_sync::failed(world, car, &why);
            false
        }
    }
}

/// `e` destroyed inside a live car: an attached module's [`module_entity_removed`], then the GameObject's colliders
/// leaving the car's actor in `GetComponentsInChildren<Collider>(true)` order, one mass round each (car-detach capture:
/// a module's 15 shapes in their collider order); its conditional-detached shapes are dropped. After its children's
/// destroys (BaseNetworkable.DoEntityDestroy kills them first).
pub fn destroyed(world: &mut World, e: Entity) {
    let Some(car) = crate::entity::bounds::parent_entity(world, e).and_then(|p| car_above(world, p)) else { return };
    if !live(world, car) {
        return;
    }
    let Some((id, prefab, def)) = data(world, e) else { return };
    if super::attached_modules::attached(world, car).contains(&e) {
        module_entity_removed(world, car, e);
    }
    let Some(mut body) = car_body(world, car) else { return };
    body.detached.retain(|(_, w)| owner(w).is_none_or(|o| o.entity != id));
    for (i, c) in prefab.colliders.iter().enumerate().filter(|(_, c)| c.attached()) {
        let words = owner_words(id, c.shape.kind(), c.shape.center(), &c.levels, &collider_conditionals(def.as_ref(), &prefab.colliders, i));
        let Some(at) = body.owners.iter().position(|w| *w == words) else { continue };
        body.shapes.swap_remove(at);
        body.owners.swap_remove(at);
        if !round(world, car, &mut body) {
            return;
        }
    }
    put(world, car, body);
}

/// port: BaseModularVehicle.ModuleEntityRemoved's `RemoveMass`.
/// TODO(exact): its RefreshModulesExcept and UpdateMountFlags are not ported here.
#[crate::probe::hit]
fn module_entity_removed(world: &mut World, car: Entity, module: Entity) {
    change_mass(world, car, module, false);
}

/// A live car's hurt trigger to `on` ([`vehicle_fixed_update_hurt_trigger`]).
pub fn hurt_trigger(world: &mut World, car: Entity, front: bool, on: bool) {
    if live(world, car) {
        vehicle_fixed_update_hurt_trigger(world, car, front, on);
    }
}

/// port: ModularCar.VehicleFixedUpdate's `hurtTriggerFront/Rear.gameObject.SetActive(on)` on the actor: an
/// inactive trigger's shape waits in `detached`, an activated one is appended back; a change is one mass round.
#[crate::probe::hit]
fn vehicle_fixed_update_hurt_trigger(world: &mut World, car: Entity, front: bool, on: bool) {
    let Some((id, prefab, def)) = data(world, car) else { return };
    let name = if front { "PlayerHurtFrontTrigger" } else { "PlayerHurtRearTrigger" };
    let Some(i) = prefab.colliders.iter().position(|c| c.attached() && c.path.ends_with(name)) else { return };
    let c = &prefab.colliders[i];
    let words = owner_words(id, c.shape.kind(), c.shape.center(), &c.levels, &collider_conditionals(def.as_ref(), &prefab.colliders, i));
    let Some(mut body) = car_body(world, car) else { return };
    match (on, body.owners.iter().position(|w| *w == words)) {
        (false, Some(at)) => {
            let shape = body.shapes.swap_remove(at);
            body.detached.push((shape, body.owners.swap_remove(at)));
        }
        (true, None) => {
            let Some(d) = body.detached.iter().position(|(_, w)| *w == words) else { return };
            let (shape, w) = body.detached.remove(d);
            body.shapes.push(shape);
            body.owners.push(w);
        }
        _ => return,
    }
    if round(world, car, &mut body) {
        put(world, car, body);
    }
}

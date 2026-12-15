//! Modular cars on the engine model: the attached modules ([`ModuleEngine`] on each
//! `VehicleModuleEngine`, their storages' loadout), the seats on the modules, the modules' fuel burn.

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::car::Module;
use rsf_vehicle::module_engine::EngineModule;

use super::storage::Loadout;
use crate::entity::Networkable;

/// A `VehicleModuleEngine`'s performance state (`IsUsable`, the fractions).
#[derive(Component, Debug, Clone, Copy)]
pub struct ModuleEngine(pub EngineModule);

fn is(world: &World, e: Entity, t: &str) -> bool {
    crate::vehicle::prefab(world, e).is_some_and(|i| i.is(t))
}

/// port: VehicleModuleEngine.InitShared — the engine's truth fields; `RefreshPerformanceStats`
/// with no storage yet (unusable, all fractions 0).
#[crate::probe::hit]
pub fn module_init(world: &mut World, e: Entity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let Some(info) = crate::vehicle::prefab(world, e).filter(|i| i.is("VehicleModuleEngine")) else { return };
    let Some(f) = info.fields.vehicle.as_ref().and_then(|v| v.engine) else { return };
    let m = EngineModule { id, kw: f.kw, idle_fuel_per_sec: f.idle_fuel_per_sec, max_fuel_per_sec: f.max_fuel_per_sec, ..Default::default() };
    world.entity_mut(e).insert(ModuleEngine(m));
}

/// `parent`'s children of type `t`, in net id order.
pub fn children(world: &mut World, parent: Entity, t: &str) -> Vec<Entity> {
    crate::children::parented_children(world, parent).into_iter().filter(|&e| is(world, e, t)).collect()
}

/// The modules among `kids` (`AttachedModuleEntities`) with each engine's live `healthFraction`
/// and its storage's loadout.
pub fn modules_among(world: &mut World, kids: &[Entity]) -> Vec<Module> {
    let mut out = Vec::new();
    for m in kids.iter().copied().filter(|&e| is(world, e, "BaseVehicleModule")).collect::<Vec<_>>() {
        let id = world.get::<Networkable>(m).map_or(0, |n| n.id.0);
        let engine = module_state(world, m);
        let parts = children(world, m, "EngineStorage").first().and_then(|&s| world.get::<Loadout>(s)).map(|l| l.0);
        out.push(Module { id, engine, parts });
    }
    out
}

/// A module's engine state with its live `healthFraction` (`Health() / MaxHealth()`).
pub fn module_state(world: &World, m: Entity) -> Option<EngineModule> {
    let mut e = world.get::<ModuleEngine>(m)?.0;
    let max = crate::combat::health_port::max_health(world, m);
    e.health_fraction = if max > 0.0 { crate::combat::state::health(world, m) / max } else { 0.0 };
    Some(e)
}

/// Keeps the model's module state on the module entities.
pub fn store_modules(world: &mut World, v: &Vehicle) {
    for m in &v.car.modules {
        let Some(e) = m.engine else { continue };
        let Some(ent) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(e.id)).copied() else { continue };
        if let Some(mut c) = world.get_mut::<ModuleEngine>(ent) {
            c.0 = e;
        }
    }
}

/// port: ModularCar.DoDecayDamage — rsf_vehicle's, over `modules` (`attached_modules::attached`).
#[crate::probe::hit]
pub fn do_decay_damage(world: &mut World, car: Entity, modules: &[Entity], damage: f32) {
    let Some(id) = world.get::<Networkable>(car).map(|n| n.id.0) else { return };
    let mut v = Vehicle { id, ..Default::default() };
    v.car.modules = modules.iter().filter_map(|&m| world.get::<Networkable>(m)).map(|n| Module { id: n.id.0, engine: None, parts: None }).collect();
    rsf_vehicle::ground::car_do_decay_damage(&mut super::env::WorldEnv::new(world, car), &v, damage);
}

/// port: VehicleModuleEngine.OnHealthChanged — `RefreshPerformanceStats` with its storage's loadout
/// (the base chain is `conditionals::on_health_changed`'s).
#[crate::probe::hit]
pub fn on_health_changed(world: &mut World, e: Entity) {
    let Some(mut m) = module_state(world, e) else { return };
    let parts = children(world, e, "EngineStorage").first().and_then(|&s| world.get::<Loadout>(s)).map(|l| l.0);
    let before = world.get::<ModuleEngine>(e).map(|x| x.0);
    rsf_vehicle::module_engine::refresh_performance_stats(&mut super::env::WorldEnv::new(world, e), &mut m, parts);
    if before != Some(m)
        && let Some(mut c) = world.get_mut::<ModuleEngine>(e)
    {
        c.0 = m;
    }
}

/// The car a seat drives: a module's seat belongs to the module's car (`allMountPoints`).
pub fn car_of(world: &World, seat: Entity) -> Option<Entity> {
    let v = crate::vehicle::vehicle_of(world, seat)?;
    if !is(world, v, "BaseVehicleModule") {
        return Some(v);
    }
    crate::vehicle::base_vehicle::module_vehicle(world, v)
}

/// `GetPlayerSeatInfo(…).isDriver` for a seat of `vehicle` (directly or on one of its modules).
pub fn is_driver_seat(world: &World, seat: Entity) -> bool {
    crate::vehicle::vehicle_of(world, seat).is_some_and(|v| crate::vehicle::is_driver_seat(world, v, seat))
}

/// `allMountPoints`' seats: a car's are its modules'.
pub fn seats(world: &mut World, v: Entity) -> Vec<Entity> {
    if !is(world, v, "ModularCar") {
        return crate::vehicle::seats_of(world, v);
    }
    children(world, v, "BaseVehicleModule").into_iter().flat_map(|m| crate::vehicle::seats_of(world, m)).collect()
}

/// port: ModularCarCodeLock.CheckEnableCentralLocking — `Reserved2` on unless a seating module with
/// a driver seat has anyone mounted.
#[crate::probe::hit]
pub fn check_enable_central_locking(world: &mut World, car: Entity) {
    if crate::base::flags::has(world, car, crate::base::flags::RESERVED2) {
        return;
    }
    for m in children(world, car, "VehicleModuleSeating") {
        let seats = crate::vehicle::seats_of(world, m);
        let driver_seat = seats.iter().any(|&s| crate::vehicle::is_driver_seat(world, m, s));
        if driver_seat && seats.iter().any(|&s| crate::vehicle::mount::mounted_on(world, s).is_some()) {
            return;
        }
    }
    crate::base::flags::set(world, car, crate::base::flags::RESERVED2, true);
}

/// `BaseVehicle.HasDriver` over the car's `allMountPoints` (its modules' seats).
pub fn has_driver(world: &mut World, car: Entity) -> bool {
    if !is(world, car, "ModularCar") {
        return crate::vehicle::has_driver(world, car);
    }
    children(world, car, "BaseVehicleModule").into_iter().any(|m| crate::vehicle::has_driver(world, m))
}

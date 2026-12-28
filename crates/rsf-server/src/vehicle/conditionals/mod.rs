//! A car module's `ConditionalObject`s (docs/server/VEHICLES.md § Module conditionals): which of
//! its colliders stand, from its socket, its neighbours, its health and the car's lock.

pub mod body_data;
#[cfg(feature = "physx")]
pub mod child_hinges;
pub mod ride_bodies;
pub mod camper;
#[cfg(feature = "physx")]
pub mod cooked_hulls;
pub mod data;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, Trs};
use rsf_physics::{Quat, Vec3};

use data::{Conditional, ModuleData, ModuleDef, Socket};

/// A module's `FirstSocketIndex` and each conditional's `IsActive` (its last refresh).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ModuleConditionals {
    pub first_socket: usize,
    pub active: Vec<bool>,
}

/// One attached module: entity, prefab, first socket, sockets taken.
#[derive(Clone, Copy)]
pub struct Placed {
    pub e: Entity,
    pub prefab: u32,
    pub first: usize,
    pub taken: usize,
}

fn prefab(world: &World, e: Entity) -> Option<u32> {
    crate::entity::spawn::template_id(world, e)
}

/// `Mathf.Approximately`.
fn approximately(a: f32, b: f32) -> bool {
    (b - a).abs() < (1e-6 * a.abs().max(b.abs())).max(f32::MIN_POSITIVE * 8.0)
}

/// port: BaseModularVehicle.TryDeduceSocketIndex — the socket within √0.1 m of the module.
#[crate::probe::hit]
fn deduce_socket(sockets: &[Socket], local: Vec3) -> Option<usize> {
    sockets.iter().position(|s| crate::math::unity::sqr_magnitude(s.position - local) < 0.1)
}

fn attached(world: &World, car: Entity, data: &ModuleData, sockets: &[Socket]) -> Vec<Placed> {
    // IsOnAVehicle / TryGetModuleAt: only modules ModuleEntityAdded took (AttachedModuleEntities) count; a module
    // parented before then (a load's, before PostServerLoad's inventory) refreshes nothing
    let added = world.get::<crate::vehicle::modular_car::ModularInventory>(car).map(|inv| inv.attached.clone()).unwrap_or_default();
    let mut out = Vec::new();
    for e in crate::entity::child_colliders::body_children(world, car) {
        if !added.contains(&e) {
            continue;
        }
        let Some(p) = prefab(world, e).filter(|p| data.modules.contains_key(p)) else { continue };
        let local = || crate::entity::bounds::local_frame(world, e).0;
        let Some(first) = recorded_socket(world, e).or_else(|| deduce_socket(sockets, local())) else { continue };
        out.push(Placed { e, prefab: p, first, taken: sockets_taken(world, e) });
    }
    out
}

/// The socket a module was made at (`AssociatedItemInstance.position`) or saved with.
/// TODO(exact): a booted save's module deduces its own; the two agree unless the save was edited.
pub(crate) fn recorded_socket(world: &World, e: Entity) -> Option<usize> {
    let module = world.get::<crate::entity::saved::Restored>(e)?.0.vehicle_module.as_ref()?;
    usize::try_from(module.socket_index).ok()
}

/// port: BaseVehicleModule.GetNumSocketsTaken — its item's `ItemModVehicleModule.socketsTaken`
/// (truth's module data; 1 without one).
#[crate::probe::hit]
fn sockets_taken(world: &World, module: Entity) -> usize {
    let def = world.get_resource::<ModuleData>().zip(prefab(world, module)).and_then(|(d, p)| d.modules.get(&p));
    def.map_or(1, |d: &ModuleDef| d.sockets)
}

/// port: BaseModularVehicle.GetSocket — `null` out of range.
#[crate::probe::hit]
fn get_socket(sockets: &[Socket], index: usize) -> Option<&Socket> {
    sockets.get(index)
}

/// port: BaseModularVehicle.TryGetModuleAt.
#[crate::probe::hit]
fn module_at(mods: &[Placed], socket: isize) -> Option<Placed> {
    let s = usize::try_from(socket).ok()?;
    mods.iter().copied().find(|m| m.first <= s && s < m.first + m.taken)
}

/// A module's prefab and `VisualGroup`.
pub type Look = (u32, u8);

/// port: BaseVehicleModule.InSameVisualGroupAs.
#[crate::probe::hit]
fn same_group(me: Look, other: Option<Look>, matching: u8) -> bool {
    let Some(o) = other else { return false };
    let (mine, theirs) = (me.1, o.1);
    let exact = o.0 == me.0;
    if mine == 0 {
        return matching != 2 && exact;
    }
    match matching {
        0 => exact || theirs == mine,
        1 => exact,
        2 => !exact && theirs == mine,
        _ => false,
    }
}

/// port: ModularVehicleSocket.ShouldBeActive.
#[crate::probe::hit]
fn socket_active(socket: &Socket, s: &data::SocketSettings) -> bool {
    let mut on = true;
    if s.on_location {
        on = match socket.location {
            2 => matches!(s.location, 2..=4),
            1 => matches!(s.location, 1 | 5 | 3),
            _ => matches!(s.location, 0 | 4 | 5),
        };
    }
    if on && s.on_wheel {
        on = socket.wheel == s.wheel;
    }
    on
}

/// port: BaseVehicleModule.RefreshConditional — health, lock, adjacency, then each socket the
/// conditional spans. `lockable` is `Vehicle.IsLockable`; `adjacent` is
/// `(TryGetAdjacentModuleInFront, TryGetAdjacentModuleBehind)`, asked only past the health and lock checks.
#[crate::probe::hit]
pub fn conditional_active(c: &Conditional, me: Placed, look: Look, adjacent: &mut dyn FnMut() -> (Option<Look>, Option<Look>), sockets: &[Socket], health: f32, lockable: bool) -> bool {
    let mut on = true;
    if c.on_health {
        let (lo, hi) = c.health;
        on = if approximately(lo, hi) { approximately(health, lo) } else { health > lo && health <= hi };
    }
    if on && c.on_lockable {
        on = lockable == c.lockable;
    }
    if on && c.on_adjacent {
        let (in_front, in_behind) = adjacent();
        let front = same_group(look, in_front, c.matching);
        let behind = same_group(look, in_behind, c.matching);
        on = match c.adjacent {
            4 => !front && !behind,
            0 => front,
            1 => behind,
            2 => !front,
            3 => !behind,
            5 => front && behind,
            _ => on,
        };
    }
    if on {
        on = c.sockets.iter().enumerate().all(|(j, s)| get_socket(sockets, me.first + j).is_some_and(|k| socket_active(k, s)));
    }
    on
}

pub(crate) fn health_fraction(world: &World, e: Entity) -> f32 {
    let max = crate::combat::health_port::max_health(world, e);
    if max > 0.0 { crate::combat::state::health(world, e) / max } else { 0.0 }
}

/// port: BaseVehicleModule.RefreshConditionals for every module on `car` (ModuleEntityAdded's
/// ModuleAdded + RefreshModulesExcept, OnHealthChanged): a module whose state changed has its
/// colliders re-placed.
#[crate::probe::hit]
pub fn refresh_car(world: &mut World, car: Entity) {
    refresh_modules(world, car, |_| true);
}

/// `refresh_car` over the modules `which` picks: ModuleAdded's own refresh and RefreshModulesExcept's.
pub fn refresh_modules(world: &mut World, car: Entity, which: impl Fn(Entity) -> bool) {
    let Some(data) = world.get_resource::<ModuleData>() else { return };
    let Some(sockets) = prefab(world, car).and_then(|p| data.chassis.get(&p)).cloned() else { return };
    if crate::combat::state::is_dead(world, car) {
        return;
    }
    let mods = attached(world, car, data, &sockets);
    let defs: Vec<Option<ModuleDef>> = mods.iter().map(|m| data.modules.get(&m.prefab).cloned()).collect();
    let looks: Vec<(Entity, Look)> = mods.iter().zip(&defs).map(|(m, d)| (m.e, (m.prefab, d.as_ref().map_or(0, |d| d.visual_group)))).collect();
    let lockable = super::modular_car::lock::has_a_lock(world, car);
    let mut changed = Vec::new();
    for (&m, def) in mods.iter().zip(&defs) {
        let Some(def) = def.as_ref().filter(|_| which(m.e)) else { continue };
        let health = health_fraction(world, m.e);
        let look = (m.prefab, def.visual_group);
        let mut adj = None;
        let mut adjacent = || *adj.get_or_insert_with(|| adjacent_looks(world, m.e, &looks));
        let active = def.conditionals.iter().map(|c| conditional_active(c, m, look, &mut adjacent, &sockets, health, lockable)).collect();
        let now = ModuleConditionals { first_socket: m.first, active };        if world.get::<ModuleConditionals>(m.e) != Some(&now) {
            changed.push((m.e, now));
        }
    }
    for (e, now) in changed {
        let old = world.get::<ModuleConditionals>(e).map(|c| c.active.clone());
        set_actives(world, car, e, old, &now.active);
        world.entity_mut(e).insert(now);
        crate::entity::colliders::move_colliders(world, e);
    }
}

/// RefreshConditional's `SetActive` per conditional in index order, on the car body's shapes: off detaches, on
/// re-attaches with each conditional's state as the loop has it (earlier ones new, later ones `old`; without `old`,
/// a load, the new ones: nothing is detached yet). Off runs whatever `old` says: the body's shapes are the state.
fn set_actives(world: &mut World, car: Entity, e: Entity, old: Option<Vec<bool>>, now: &[bool]) {
    for k in 0..now.len() {
        if !now[k] {
            crate::vehicle::car_sync::conditional_off(world, car, e, k);
        } else if old.as_ref().is_some_and(|o| o.get(k) == Some(&false)) {
            let at = |j: u32| {
                let j = j as usize;
                if j <= k { now.get(j) } else { old.as_ref().and_then(|o| o.get(j)) }.copied().unwrap_or(true)
            };
            crate::vehicle::car_sync::conditional_on(world, car, e, k, &at);
        }
    }
}

/// `OnHealthChanged(old, new)` on a car module: rsf_vehicle's BaseVehicleModule port, over
/// `engine::modular_env`'s hooks.
pub fn on_health_changed(world: &mut World, module: Entity, old: f32, new: f32) {
    if !crate::vehicle::prefab(world, module).is_some_and(|i| i.is("BaseVehicleModule")) {
        return;
    }
    let Some(id) = world.get::<crate::entity::Networkable>(module).map(|n| n.id.0) else { return };
    rsf_vehicle::modular::module_on_health_changed(&mut crate::vehicle::engine::env::WorldEnv::new(world, module), id, old, new);
}

/// `(TryGetAdjacentModuleInFront, TryGetAdjacentModuleBehind)` of `module`: rsf_vehicle's ports
/// over `engine::modular_env`, as the looks of the attached modules.
fn adjacent_looks(world: &mut World, module: Entity, looks: &[(Entity, Look)]) -> (Option<Look>, Option<Look>) {
    let Some(id) = world.get::<crate::entity::Networkable>(module).map(|n| n.id.0) else { return (None, None) };
    let mut env = crate::vehicle::engine::env::WorldEnv::new(world, module);
    let front = rsf_vehicle::modular::adjacent_module_in_front(&mut env, id);
    let behind = rsf_vehicle::modular::adjacent_module_behind(&mut env, id);
    let look = |n: Option<u64>| n.and_then(|n| crate::farming::entity_of(world, n)).and_then(|e| looks.iter().find(|l| l.0 == e)).map(|l| l.1);
    (look(front), look(behind))
}

/// port: BaseVehicleModule.get_FirstSocketIndex — ModuleAdded's socket (ours: the one it sits at);
/// -1 off a car.
#[crate::probe::hit]
pub(crate) fn first_socket_index(world: &World, module: Entity) -> i32 {
    let car = crate::vehicle::base_vehicle::module_vehicle(world, module);
    car.and_then(|c| socket_of(world, c, module)).and_then(|s| i32::try_from(s).ok()).unwrap_or(-1)
}

/// [`sockets_taken`] as vanilla's `int`.
pub(crate) fn num_sockets_taken(world: &World, module: Entity) -> i32 {
    i32::try_from(sockets_taken(world, module)).unwrap_or(i32::MAX)
}

/// `TryGetModuleAt(socket)` on `car`.
pub(crate) fn module_at_socket(world: &World, car: Entity, socket: i32) -> Option<Entity> {
    let data = world.get_resource::<ModuleData>()?;
    let sockets = data.chassis.get(&prefab(world, car)?)?;
    module_at(&attached(world, car, data, sockets), socket as isize).map(|m| m.e)
}

/// The socket `module` sits at on its car (`attached`'s deduction), for `FirstSocketIndex` and the
/// module item.
pub(crate) fn socket_of(world: &World, car: Entity, module: Entity) -> Option<usize> {
    let data = world.get_resource::<ModuleData>()?;
    let sockets = data.chassis.get(&prefab(world, car)?)?;
    attached(world, car, data, sockets).into_iter().find(|m| m.e == module).map(|m| m.first)
}

/// `RefreshConditionals(canGib)`: its car's modules refresh (only a changed one is re-placed),
/// then `module`'s PostConditionalRefresh.
pub fn refresh_conditionals(world: &mut World, module: Entity) {
    if world.get::<ModuleConditionals>(module).is_some()
        && let Some(car) = crate::vehicle::base_vehicle::module_vehicle(world, module)
    {
        refresh_car(world, car);
        camper::post_conditional_refresh(world, module);
    }
}

/// The module-space centres of `e`'s colliders under an inactive conditional; `None` before its
/// first refresh (the prefab's state: every one on).
fn disabled(world: &World, e: Entity) -> Option<Vec<Vec3>> {
    let state = world.get::<ModuleConditionals>(e)?;
    let def: &ModuleDef = world.get_resource::<ModuleData>()?.modules.get(&prefab(world, e)?)?;
    let off = def.conditionals.iter().zip(&state.active).filter(|(_, a)| !**a);
    Some(off.flat_map(|(c, _)| c.colliders.iter().copied()).collect())
}

/// Whether a part of module `e`'s prefab stands (its GameObject active); `None`: not a refreshed
/// module. Parts match truth's colliders by module-space centre (a mesh's is its bounds', hence
/// the slack; `conditional_colliders_match_parts`).
pub fn keep<'a>(world: &World, e: Entity, lib: &'a ColliderLibrary) -> Option<impl Fn(&Part) -> bool + 'a> {
    let off = disabled(world, e)?;
    let local = Trs { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };
    Some(move |p: &Part| {
        let c = lib.place_part(p, &local, None).map(|g| g.aabb().center());
        !c.is_some_and(|c| off.iter().any(|o| (*o - c).length_squared() < 4e-4))
    })
}

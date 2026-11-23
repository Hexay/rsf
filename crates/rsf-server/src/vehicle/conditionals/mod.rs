//! A car module's `ConditionalObject`s (docs/server/VEHICLES.md § Module conditionals): which of
//! its colliders stand, from its socket, its neighbours, its health and the car's lock.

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
    sockets.iter().position(|s| (s.position - local).length_squared() < 0.1)
}

fn attached(world: &World, car: Entity, data: &ModuleData, sockets: &[Socket]) -> Vec<Placed> {
    let mut out = Vec::new();
    for e in crate::entity::child_colliders::body_children(world, car) {
        let (Some(p), Some(tf)) = (prefab(world, e), world.get::<crate::entity::Transform>(e)) else { continue };
        let (Some(def), Some(first)) = (data.modules.get(&p), deduce_socket(sockets, tf.position.into())) else { continue };
        out.push(Placed { e, prefab: p, first, taken: sockets_taken(def) });
    }
    out
}

/// port: BaseVehicleModule.GetNumSocketsTaken — its item's `ItemModVehicleModule.socketsTaken`
/// (truth's module data; 1 without one).
#[crate::probe::hit]
fn sockets_taken(def: &ModuleDef) -> usize {
    def.sockets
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

/// port: BaseVehicleModule.InSameVisualGroupAs.
#[crate::probe::hit]
fn same_group(data: &ModuleData, me: Placed, other: Option<Placed>, matching: u8) -> bool {
    let Some(o) = other else { return false };
    let group = |p: u32| data.modules.get(&p).map_or(0, |d| d.visual_group);
    let (mine, theirs) = (group(me.prefab), group(o.prefab));
    let exact = o.prefab == me.prefab;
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
/// conditional spans. Car locks are not modelled (`IsLockable` false).
#[crate::probe::hit]
pub fn conditional_active(data: &ModuleData, c: &Conditional, me: Placed, mods: &[Placed], sockets: &[Socket], health: f32) -> bool {
    let mut on = true;
    if c.on_health {
        let (lo, hi) = c.health;
        on = if approximately(lo, hi) { approximately(health, lo) } else { health > lo && health <= hi };
    }
    if on && c.on_lockable {
        on = !c.lockable;
    }
    if on && c.on_adjacent {
        let front = same_group(data, me, module_at(mods, me.first as isize - 1), c.matching);
        let behind = same_group(data, me, module_at(mods, (me.first + me.taken) as isize), c.matching);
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
    let max = crate::clocks::decay::max_health(world, e);
    if max > 0.0 { crate::combat::state::health(world, e) / max } else { 0.0 }
}

/// port: BaseVehicleModule.RefreshConditionals for every module on `car` (ModuleEntityAdded's
/// ModuleAdded + RefreshModulesExcept, OnHealthChanged): a module whose state changed has its
/// colliders re-placed.
#[crate::probe::hit]
pub fn refresh_car(world: &mut World, car: Entity) {
    let Some(data) = world.get_resource::<ModuleData>() else { return };
    let Some(sockets) = prefab(world, car).and_then(|p| data.chassis.get(&p)).cloned() else { return };
    if crate::combat::state::is_dead(world, car) {
        return;
    }
    let mods = attached(world, car, data, &sockets);
    let mut changed = Vec::new();
    for &m in &mods {
        let Some(def) = data.modules.get(&m.prefab) else { continue };
        let health = health_fraction(world, m.e);
        let active = def.conditionals.iter().map(|c| conditional_active(data, c, m, &mods, &sockets, health)).collect();
        let now = ModuleConditionals { first_socket: m.first, active };
        if world.get::<ModuleConditionals>(m.e) != Some(&now) {
            changed.push((m.e, now));
        }
    }
    for (e, now) in changed {
        world.entity_mut(e).insert(now);
        crate::entity::colliders::move_colliders(world, e);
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

/// The socket `module` sits at on its car (`attached`'s deduction), for `FirstSocketIndex` and the
/// module item.
pub(crate) fn socket_of(world: &World, car: Entity, module: Entity) -> Option<usize> {
    let data = world.get_resource::<ModuleData>()?;
    let sockets = data.chassis.get(&prefab(world, car)?)?;
    attached(world, car, data, sockets).into_iter().find(|m| m.e == module).map(|m| m.first)
}

/// `RefreshConditionals(canGib)`: its car's modules refresh (only a changed one is re-placed).
pub fn refresh_conditionals(world: &mut World, module: Entity) {
    if world.get::<ModuleConditionals>(module).is_some()
        && let Some(car) = crate::vehicle::base_vehicle::module_vehicle(world, module)
    {
        refresh_car(world, car);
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

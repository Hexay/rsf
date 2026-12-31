//! A vehicle's seats and the save: whether a spawned one is saved, and what a load makes again.

use bevy_ecs::prelude::*;

use super::templates::{Attach, ChildDef, ChildTemplates};
use crate::deployable::ctx::is;
use crate::entity::hierarchy_port::enable_saving;
use crate::entity::Networkable;
use crate::truth::Prefabs;
use crate::vehicle::conditionals::camper::mountables;
use crate::vehicle::base_vehicle::vehicle_parent;
use crate::vehicle::mount::vehicle_update_mount_flags;
use crate::vehicle::seats_of;
use crate::vehicle::spawned::MountPointSeats;

/// `BaseVehicle.SpawnMountPoint`'s `EnableSaving(enableSaving)`: a seat is saved as its vehicle is, whatever its prefab says
/// (a sofa's, a mess table's and a bike's are off).
pub(super) fn saved_as_vehicle(world: &mut World, seat: Entity, vehicle: Entity) {
    if is(world, vehicle, "BaseVehicle") && is(world, seat, "BaseMountable") {
        let wants = crate::persist::held_saving::saves(world, vehicle);
        enable_saving(world, seat, wants);
    }
}

/// The template child of each of `v`'s mount points that has one, with the point's index.
fn seat_defs<'d>(world: &World, v: Entity, defs: &'d [ChildDef]) -> Vec<(i32, &'d ChildDef)> {
    let prefabs = world.resource::<Prefabs>();
    let info = world.get::<Networkable>(v).and_then(|n| prefabs.get(n.prefab_id));
    let mut free: Vec<&ChildDef> = defs.iter().filter(|d| !d.skip && !d.embedded && matches!(d.attach, Attach::Parent { index: 0, .. })).collect();
    let mut out = Vec::new();
    for (i, m) in (0..).zip(info.and_then(|i| i.fields.vehicle.as_ref()).iter().flat_map(|v| &v.mount_points)) {
        if let Some(at) = free.iter().position(|d| prefabs.get(d.prefab).is_some_and(|p| p.path.to_lowercase() == m.prefab)) {
            out.push((i, free.remove(at)));
        }
    }
    out
}

/// port: BaseVehicle.CheckAndSpawnMountPoints — a loaded vehicle's: the saved seats are saved again, the points without one get a new one, then
/// `UpdateMountFlags` up to its `VehicleParent` (a module's car).
// TODO(exact): a seat of a prefab with saving off joins the save list here, ours as its record loads
#[crate::probe::hit]
pub fn check_and_spawn_mount_points(world: &mut World, v: Entity) {
    fill_mount_points(world, v);
    vehicle_update_mount_flags(world, v);
    if let Some(car) = vehicle_parent(world, v) {
        vehicle_update_mount_flags(world, car);
    }
}

fn fill_mount_points(world: &mut World, v: Entity) {
    let mut seats = mountables(world, v);
    // gotcha: saves of ours before 2027 lack seats; the id of a lacking one may be another vehicle's new seat by now
    seats.retain(|&(_, s)| super::parent_of(world, s) == Some(v));
    for &(_, seat) in &seats {
        enable_saving(world, seat, true);
    }
    let Some(defs) = world.get::<Networkable>(v).and_then(|n| world.get_resource::<ChildTemplates>()?.get(n.prefab_id)) else { return };
    let mut missing = seat_defs(world, v, &defs);
    missing.retain(|(i, _)| !seats.iter().any(|(at, _)| at == i));
    if missing.is_empty() {
        return;
    }
    for &(i, def) in &missing {
        let before = seats_of(world, v);
        super::spawn::spawn_filtered(world, v, |d| std::ptr::eq(d, def));
        seats.extend(seats_of(world, v).into_iter().find(|s| !before.contains(s)).map(|s| (i, s)));
    }
    seats.sort_unstable_by_key(|&(i, _)| i);
    world.entity_mut(v).insert(MountPointSeats(seats));
}

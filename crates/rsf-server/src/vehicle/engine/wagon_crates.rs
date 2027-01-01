//! `TrainCarUnloadableLoot`: the crates on a loot wagon, and what a destroyed train car drops.
//! `lootContainers` is no state of its own: vanilla fills it from these children, at spawn and on load.

use bevy_ecs::prelude::*;

use crate::admin::containers::with_inventory;
use crate::deployable::ctx;
use crate::entity::spawn::create_entity_rotated;
use crate::math::Vec3;
use crate::notify::gesture::set_locked;
use crate::truth::Prefabs;

pub const CLASS: &str = "TrainCarUnloadableLoot";

/// `lootContainers`
fn loot_containers(world: &mut World, car: Entity) -> Vec<Entity> {
    if !ctx::is(world, car, super::wagon_loot::CLASS) {
        return Vec::new();
    }
    let kids = crate::children::parented_children(world, car);
    kids.into_iter().filter(|&c| ctx::is(world, c, "LootContainer") && !ctx::is(world, c, "LockedByEntCrate")).collect()
}

fn lock(world: &mut World, container: Entity, locked: bool) {
    with_inventory(world, container, |_, c| set_locked(c, locked));
}

/// port: TrainCarUnloadableLoot.Spawn — after `base.Spawn()`, a fresh wagon only: each crate spawns at its local pose in
/// the world, then becomes the wagon's.
#[crate::probe::hit]
pub fn spawn(world: &mut World, car: Entity) {
    if !ctx::is(world, car, CLASS) {
        return;
    }
    let Some(info) = crate::vehicle::prefab(world, car).cloned() else { return };
    let layouts = info.fields.vehicle.as_ref().map(|v| v.loot_layouts.clone()).unwrap_or_default();
    let n = i32::try_from(layouts.len()).unwrap_or(0);
    let picked = crate::rand::unpinned_range_int(world, "TrainCarUnloadableLoot.Spawn", 0, n);
    let Some(layout) = usize::try_from(picked).ok().and_then(|i| layouts.get(i)) else { return };
    let positions = world.resource::<Prefabs>().field_poses.all(info.id, "lootPositions").to_vec();
    for (path, at) in layout.iter().zip(positions.iter().flatten()) {
        let Some(prefab) = world.resource::<Prefabs>().id_of(path) else { continue };
        let p = at.position;
        let Some(crated) = create_entity_rotated(world, prefab, Vec3::new(p.x, p.y, p.z), at.rotation) else { continue };
        crate::children::parenting::set_parent(world, crated, Some(car), 0, false, false);
        let locked = !super::wagon_loot::is_empty(world, car);
        lock(world, crated, locked);
    }
}

/// `EndEmptyProcess` of an empty wagon: its crates open.
pub(super) fn unlock(world: &mut World, car: Entity) {
    for c in loot_containers(world, car) {
        lock(world, c, false);
    }
}

/// port: TrainCarUnloadable.DoServerDestroy — `vehicle.vehiclesdroploot` (on): the crates that are not locked.
/// port: TrainCar.DoServerDestroy — then the car leaves its couplings and its train, and its own box drops.
#[crate::probe::hit]
pub fn do_server_destroy(world: &mut World, car: Entity) {
    let Some(info) = crate::vehicle::prefab(world, car).filter(|i| i.is("TrainCar")).cloned() else { return };
    for c in loot_containers(world, car) {
        if crate::loot::source::get(world, None, c).is_some_and(|i| !i.is_locked()) {
            crate::loot::drop_items(world, c);
        }
    }
    super::train_leave::on_destroy(world, car);
    if let Some(s) = crate::vehicle::loot::child_storage(world, &info, car, "itemStoragePrefab") {
        crate::loot::drop_items(world, s);
    }
}

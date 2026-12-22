//! A group's or population's spawn: `GameManager.CreateEntity` through `BaseEntity.Spawn`.

use bevy_ecs::prelude::*;

use super::npc;
use crate::math::Vec3;
use crate::spawn::quat::Quat;
use crate::truth::Prefabs;

/// [`create_in`] of a spawn group's spawn (its `Spawnable.Population` stays null).
pub(crate) fn create(world: &mut World, prefab: u32, pos: Vec3, rot: Quat, unsaved: bool) -> Option<Entity> {
    create_in(world, prefab, pos, rot, unsaved, None)
}

#[crate::probe::hit]
/// port: GameManager.CreateEntity of a group's spawn: the net id, then
/// ServerInit (BaseEntity's position tick first, then the type's), `enableSaving` off when the
/// group blocks it; a dwelling's groups wake (`AwakeFromInstantiate`) before it spawns.
/// port: BaseEntity.Spawn
/// `population`: SpawnHandler.Spawn's `Spawnable.Population`, set before `Spawn` (ServerInit's
/// `IsPopulationSpawn` reads it).
pub(crate) fn create_in(world: &mut World, prefab: u32, pos: Vec3, rot: Quat, unsaved: bool, population: Option<u32>) -> Option<Entity> {
    create_in_as(world, None, prefab, pos, rot, unsaved, population)
}

/// [`create_in`] with `id` (vanilla's recorded uid) in place of a claimed pin's.
pub(crate) fn create_in_as(world: &mut World, id: Option<crate::entity::NetId>, prefab: u32, pos: Vec3, rot: Quat, unsaved: bool, population: Option<u32>) -> Option<Entity> {
    let info = world.resource::<Prefabs>().get(prefab)?.clone();
    let nested = info.is("NPCDwelling").then(|| npc::dwelling_awake(world, prefab, pos, rot));
    let id = id.or_else(|| crate::populate::claim::claim(world, prefab, pos).map(crate::entity::NetId));
    if let Some(id) = id {
        // its contents' ids follow it, as vanilla's
        world.resource_mut::<crate::entity::NetIds>().take_next_as(id.0);
    }
    // Gotcha: the Transform keeps CreateEntity's quaternion, not its Euler round trip (ulps that
    // move ray hits by ~1e-3 at |x| ≈ 5000: a dock dwelling's deck).
    let stored = crate::entity::bounds::StoredRotation::new(rsf_physics::quat(rot.x, rot.y, rot.z, rot.w));
    let euler = stored.euler;
    let e = crate::entity::spawn::create_prefab_with(world, id, prefab, pos, euler, Vec3::new(1.0, 1.0, 1.0), stored)?;
    if let Some(population) = population {
        world.entity_mut(e).insert(crate::entity::spawn::Spawnable { population, prefab, position: pos });
    }
    crate::npc::brain::agent::on_enable(world, e);
    npc::init_shared(world, e);
    npc::position_tick(world, e, &info);
    crate::lifecycle::server_init(world, e);
    if info.is("NPCPlayer") {
        npc::server_init(world, e, prefab);
    } else if info.is("BaseNPC2") {
        npc::gen2_init(world, e, prefab);
    }
    if let Some(groups) = nested {
        npc::dwelling_spawned(world, e, prefab, groups);
    }
    // a vehicle's children follow base.Spawn's first update (BaseEntity.Spawn's BroadcastOnParentSpawning,
    // BaseVehicle.SpawnSubEntities); a marker is ServerInit's. TODO(exact): other roots' embedded children too
    let after_update = crate::children::spawns_own(world, e);
    if !after_update {
        spawn_children(world, e);
    }
    if unsaved {
        crate::persist::save_list::disable_saving(world, e);
        if let Some(items) = world.get::<crate::loot::LootInventory>(e).map(|l| l.0.items.clone()) {
            crate::persist::held_saving::forbid(world, &items);
        }
    }
    crate::entity::network::send_network_update_immediate(world, e);
    if after_update {
        spawn_children(world, e);
    }
    crate::lifecycle::spawned(world, e);
    #[cfg(feature = "physx")]
    crate::item_physics::physx::spawned(world, e);
    Some(e)
}

fn spawn_children(world: &mut World, e: Entity) {
    crate::children::spawn_for_group(world, e);
    crate::entity::components_port::broadcast_on_parent_spawning(world, e);
}

//! Deep sea islands' nav meshes as `NPCSpawner` sees them: an island's spawners wait
//! (`Invoke(LateSpawn)`) until `GenerateIslandNavMeshes` reaches it. The meshes: TODO.

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;

use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};
use crate::spawn_group::GroupSender;

/// `NPCSpawner.SpawnInitial`'s `Vis.Entities` mask for the island.
const ISLAND_MASK: i32 = 8_454_145;
pub const LATE_SPAWN: &str = "NPCSpawner.LateSpawn";

/// An island whose `IndependantNavmesh` is built.
#[derive(Component, Debug)]
pub struct NavBuilt;

/// The island within 10 m of `pos` when it is inside the deep sea (`Vis.Entities`' first).
fn island_at(world: &World, pos: rsf_physics::Vec3) -> Option<Entity> {
    if !crate::deep_sea::is_inside_deep_sea(pos) {
        return None;
    }
    let volume = rsf_physics::Volume::Sphere { center: pos, radius: 10.0 };
    let owners = world.resource::<crate::physics::Physics>().world.overlap_owners(&volume, &QueryFilter::mask(ISLAND_MASK));
    let islands = world.get_resource::<crate::deep_sea_open::Content>()?.0[crate::deep_sea_open::ISLANDS].clone();
    islands.into_iter().find(|&i| world.get::<crate::entity::Networkable>(i).is_some_and(|n| owners.contains(&n.id.0)))
}

#[crate::probe::hit]
/// port: NPCSpawner.WaitingForNavMesh — an island's `monumentNavMesh.IsBuilding`; elsewhere
/// ours' meshes are ready.
pub fn waiting_for_nav_mesh(world: &World, pos: crate::math::Vec3) -> bool {
    island_at(world, rsf_physics::v3(pos.x, pos.y, pos.z)).is_some_and(|i| world.get::<NavBuilt>(i).is_none())
}

/// `Invoke(LateSpawn, delay)` on group `i`'s sender.
pub fn invoke_late_spawn(world: &mut World, i: usize, delay: f32) {
    let sender = world.query::<(Entity, &GroupSender)>().iter(world).find(|(_, g)| g.0 == i).map(|(e, _)| e);
    let sender = sender.unwrap_or_else(|| world.spawn(GroupSender(i)).id());
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.queue_add(InvokeAction { key: Key { sender, method: LATE_SPAWN }, id: 0, initial: delay, repeat: -1.0, random: 0.0 });
    }
}

#[crate::probe::hit]
/// port: NPCSpawner.LateSpawn — SpawnInitial once the mesh is built, else again in 5 s.
pub fn late_spawn(world: &mut World, sender: Entity) {
    let Some(GroupSender(i)) = world.get::<GroupSender>(sender).copied() else { return };
    let pos = world.resource::<crate::spawn_group::SpawnGroups>().live[i].def.position;
    if waiting_for_nav_mesh(world, pos) {
        invoke_late_spawn(world, i, 5.0);
    } else {
        crate::spawn_group::spawn_initial(world, i);
    }
}

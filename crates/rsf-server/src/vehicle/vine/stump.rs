//! `VineSwingingTreeStump`: what a killed `VineSwingingTree` leaves, and the tree it grows again.

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, QueryFilter, Vec3};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, TreeRespawn};

use super::VineTimer;
use super::trees::{is_tree, refresh, vines, vines_mut};
use crate::deployable::ctx;
use crate::determinism::start;
use crate::entity::bounds::{self, StoredRotation};
use crate::entity::invoke::Invoke;
use crate::entity::save::SaveInfo;
use crate::entity::{Networkable, invoke_lockstep, spawn};
use crate::events::raw_field;
use crate::physics::Physics;
use crate::truth::Prefabs;

const PLAYER_SERVER: i32 = 131_072;
const TREE: i32 = 1_073_741_824;
const RESPAWN: Invoke = Invoke::Vine(VineTimer::RespawnTree);

/// A stump's server fields.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stump {
    /// `Time.time` when `treeRespawnTime` is 0
    respawn_at: f32,
    tree: i32,
}

fn is_stump(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "VineSwingingTreeStump")
}

/// `CreateEntity(path, transform.position, transform.rotation)` of `like`, with `before_spawn` ahead of `Spawn`.
fn create_at(world: &mut World, path: &str, like: Entity, before_spawn: impl FnOnce(&mut World, Entity)) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(path)?;
    let (at, turn) = bounds::world_frame(world, like);
    let stored = StoredRotation::new(turn);
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = spawn::create_prefab_with(world, None, prefab, at.into(), stored.euler, one, stored)?;
    before_spawn(world, e);
    spawn::finish_entity(world, e);
    Some(e)
}

/// The end of `VineSwingingTree.DoServerDestroy`.
pub(super) fn leave(world: &mut World, tree: Entity) {
    let path = raw_field(world, tree, "StumpPrefab").and_then(|v| v.as_str().map(str::to_owned));
    let Some(from) = world.get::<Networkable>(tree).map(|n| n.prefab_id) else { return };
    if let Some(path) = path {
        create_at(world, &path, tree, |world, stump| initialize_tree(world, stump, from));
    }
}

fn tree_prefabs(world: &World, stump: Entity) -> Vec<String> {
    let v = raw_field(world, stump, "TreePrefabs");
    v.iter().filter_map(|v| v.as_array()).flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect()
}

/// port: VineSwingingTreeStump.InitializeTree
#[crate::probe::hit]
fn initialize_tree(world: &mut World, stump: Entity, from: u32) {
    let time = |world: &World, name| raw_field(world, stump, name).and_then(|v| v.as_f64()).unwrap_or_default() as f32;
    let (min, max) = (time(world, "MinTreeRespawnTime"), time(world, "MaxTreeRespawnTime"));
    let respawn_at = start::time(world) + crate::rand::range(world, "VineSwingingTreeStump.InitializeTree", min, max);
    let delay = respawn_at - start::time(world);
    invoke_lockstep::invoke(world, stump, RESPAWN, delay);
    let prefabs = world.resource::<Prefabs>();
    let tree = (0..).zip(tree_prefabs(world, stump)).find(|(_, p)| prefabs.id_of(p) == Some(from)).map_or(0, |(i, _)| i);
    let id = ctx::net_id(world, stump);
    vines_mut(world).stumps.insert(id, Stump { respawn_at, tree });
}

/// port: VineSwingingTreeStump.RespawnTree
#[crate::probe::hit]
pub(super) fn respawn_tree(world: &mut World, stump: Entity) -> bool {
    let index = vines(world).stumps.get(&ctx::net_id(world, stump)).map_or(0, |s| s.tree);
    let Some(path) = usize::try_from(index).ok().and_then(|i| tree_prefabs(world, stump).into_iter().nth(i)) else { return false };
    if !is_tree_respawn_clear(world, stump) {
        invoke_lockstep::invoke(world, stump, RESPAWN, 10.0);
        return false;
    }
    if let Some(tree) = create_at(world, &path, stump, |_, _| {}) {
        notify_nearby_trees_spawned(world, tree);
    }
    crate::entity::kill::kill(world, stump);
    true
}

/// port: VineSwingingTree.NotifyNearbyTreesSpawned
#[crate::probe::hit]
fn notify_nearby_trees_spawned(world: &mut World, tree: Entity) {
    let at = bounds::world_frame(world, tree).0;
    for near in crate::weapons::explosive::radius::vis_entities(world, at, 64.0, TREE) {
        if near != tree && is_tree(world, near) {
            refresh(world, near);
        }
    }
}

/// port: VineSwingingTreeStump.IsTreeRespawnClear — no player in `PreventBuildingVolume`, the prefab's Prevent_Building colliders.
#[crate::probe::hit]
fn is_tree_respawn_clear(world: &World, stump: Entity) -> bool {
    let (Some(phys), Some(prefab)) = (world.get_resource::<Physics>(), world.get::<Networkable>(stump).map(|n| n.prefab_id)) else { return true };
    let (at, turn) = bounds::world_frame(world, stump);
    let mut volumes = Vec::new();
    phys.library.instantiate_prevent(prefab, at, turn, Vec3 { x: 1.0, y: 1.0, z: 1.0 }, &mut volumes);
    let players = QueryFilter::mask(PLAYER_SERVER).with_triggers();
    !volumes.iter().any(|(c, _)| match &c.geom {
        Geom::Box(b) => phys.world.check_box(b.center, b.half, b.rotation, &players),
        Geom::Capsule { a, b, radius, .. } => phys.world.check_capsule(*a, *b, *radius, &players),
        _ => false,
    })
}

/// port: VineSwingingTreeStump.Load
#[crate::probe::hit]
pub(super) fn load(world: &mut World, e: Entity) {
    let saved = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.tree_respawn.clone());
    let Some(saved) = saved.filter(|_| is_stump(world, e)) else { return };
    let respawn_at = start::load_time(world) + saved.time_to_respawn;
    let id = ctx::net_id(world, e);
    vines_mut(world).stumps.insert(id, Stump { respawn_at, tree: saved.tree_index });
    invoke_lockstep::invoke_spawning(world, e, RESPAWN, saved.time_to_respawn);
}

/// port: VineSwingingTreeStump.Save — `treeRespawn` goes to the disk only.
#[crate::probe::hit]
pub(super) fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(s) = vines(world).stumps.get(&ctx::net_id(world, e)).filter(|_| is_stump(world, e)) else { return };
    msg.tree_respawn = info.for_disk.then(|| Box::new(TreeRespawn { time_to_respawn: s.respawn_at - info.game_time(world), tree_index: s.tree }));
}

pub(super) fn forget(world: &mut World, e: Entity) {
    let id = ctx::net_id(world, e);
    vines_mut(world).stumps.remove(&id);
}

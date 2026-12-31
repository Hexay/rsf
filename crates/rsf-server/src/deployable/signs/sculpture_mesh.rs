//! What a sculpture's block is to the physics: the marched collision mesh (`MarchingCubesManager`, `sharedMeshCollider`) on
//! its pedestal, none until the first march, and the stone's push trigger (`AdjustCollidersForPlayerIntersection`).
//! TODO(exact): the convars `GeneratorPoolCount`, `ColliderMipLevel` and `UseConvexColliders` (their defaults here), and
//! `excludeLayers` 0x1000 for the 3 s after a carving (contacts of layer 12 only).

use std::sync::Arc;

use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use rsf_deploy::{sculpt, sculpt_mesh};
use rsf_physics::layers::layer;
use rsf_physics::library::{Part, PartShape, Trs};
use rsf_physics::mesh::TriMesh;
use rsf_physics::{Quat, Vec3, v3};

use super::sculpture_data as data;
use crate::deployable::ctx;
use crate::entity::colliders;
use crate::entity::file_request::FileRequests;

/// `MarchingCubesManager.GeneratorPoolCount`
const GENERATORS: usize = 4;
/// `MarchingCubesManager.ColliderMipLevel`
const COLLIDER_MIP: u32 = 1;
/// `gridScale` and the stone's and the ice's `gridOffset.y`, not in entities.json: `rsf-assets-scan <Bundles> --scripts BaseSculpture`.
const GRID_SCALE: f32 = 0.03125;
const OFFSET_STONE: f32 = -18.2;
const OFFSET_ICE: f32 = -20.0;
/// The `localPosition` of `Block` and `IceBlock`, which hold `sharedMeshCollider`.
const BLOCK: Vec3 = v3(0.0, 0.738, 0.0);

/// `sharedMeshCollider` with its marched mesh.
#[derive(Debug)]
pub struct Marched {
    pub part: Part,
    pub mesh: [Arc<TriMesh>; 1],
}

/// `playerPushCollider.transform.localScale.y` and `playerPushTrigger.pushVelocity`.
#[derive(Debug, Clone, Copy)]
pub struct Push {
    pub scale_y: f32,
    pub velocity: f32,
}

/// `MarchingCubesManager`'s lists, and what they and a carving leave on each sculpture.
#[derive(Default)]
pub struct Blocks {
    generation_queue: Vec<Entity>,
    awaiting_physics_assignment: Vec<(Entity, Option<Arc<Marched>>)>,
    marched: EntityHashMap<Arc<Marched>>,
    push: EntityHashMap<Push>,
}

/// `e`'s block collider; `None`: no mesh.
pub fn marched(world: &World, e: Entity) -> Option<Arc<Marched>> {
    world.get_resource::<FileRequests>()?.blocks.marched.get(&e).cloned()
}

/// Every sculpture with a block collider of its own.
pub fn carved(world: &World) -> Vec<Entity> {
    world.get_resource::<FileRequests>().map(|f| f.blocks.marched.keys().copied().collect()).unwrap_or_default()
}

/// The stone's push trigger as its last carving left it; `None`: as in the prefab.
pub fn push(world: &World, e: Entity) -> Option<Push> {
    world.get_resource::<FileRequests>()?.blocks.push.get(&e).copied()
}

/// `MarchingCubesManager.Enqueue`: a queued one keeps its place.
pub(super) fn enqueue(world: &mut World, e: Entity) {
    let queue = &mut world.get_resource_or_init::<FileRequests>().into_inner().blocks.generation_queue;
    if !queue.contains(&e) {
        queue.push(e);
    }
}

fn march(world: &mut World, e: Entity) -> Option<Arc<Marched>> {
    let cells = data::current_cells(world, e);
    let offset = if data::is_stone(world, e) { OFFSET_STONE } else { OFFSET_ICE };
    let (vertices, indices) =
        sculpt_mesh::collision_mesh(&cells, data::grid(world, e).map(usize::from), [0.0, offset, 0.0], GRID_SCALE, COLLIDER_MIP);
    let mesh = TriMesh::new(vertices.into_iter().map(|[x, y, z]| v3(x, y, z)).collect(), &indices)?;
    let block = Trs { position: BLOCK, rotation: Quat::IDENTITY, scale: Vec3::ONE };
    let part = Part { layer: layer::DEPLOYED, exclude_layers: 0, chain: vec![block], shape: PartShape::Mesh { mesh: 0, convex: false } };
    Some(Arc::new(Marched { part, mesh: [Arc::new(mesh)] }))
}

/// port: MarchingCubesManager.ProcessQueue — LateUpdate: the first queued ones, one a generator.
#[crate::probe::hit]
pub fn process_queue(world: &mut World) {
    if world.get_resource::<FileRequests>().is_none_or(|f| f.blocks.generation_queue.is_empty()) {
        return;
    }
    let mut queue = std::mem::take(&mut world.resource_mut::<FileRequests>().blocks.generation_queue);
    queue.retain(|&e| world.get_entity(e).is_ok());
    let due: Vec<Entity> = queue.drain(..queue.len().min(GENERATORS)).collect();
    let done: Vec<_> = due.into_iter().map(|e| (e, march(world, e))).collect();
    let blocks = &mut world.resource_mut::<FileRequests>().into_inner().blocks;
    blocks.generation_queue = queue;
    blocks.awaiting_physics_assignment.extend(done);
}

/// port: MarchingCubesManager.FixedUpdate
#[crate::probe::hit]
pub fn fixed_update(world: &mut World) {
    if world.get_resource::<FileRequests>().is_none_or(|f| f.blocks.awaiting_physics_assignment.is_empty()) {
        return;
    }
    for (e, mesh) in std::mem::take(&mut world.resource_mut::<FileRequests>().blocks.awaiting_physics_assignment) {
        if world.get_entity(e).is_err() {
            continue;
        }
        let blocks = &mut world.resource_mut::<FileRequests>().into_inner().blocks;
        match mesh {
            Some(m) => _ = blocks.marched.insert(e, m),
            None => _ = blocks.marched.remove(&e),
        }
        colliders::rebuild_colliders(world, e);
    }
}

/// port: BaseSculpture.AdjustCollidersForPlayerIntersection — only the stone has a `playerPushCollider`.
#[crate::probe::hit]
pub(super) fn adjust_colliders_for_player_intersection(world: &mut World, e: Entity, cells: &[u8]) {
    if !data::is_stone(world, e) {
        return;
    }
    let grid = data::grid(world, e);
    // as-ok: a layer below the grid's 36
    let scale_y = sculpt::max_y_layer(cells, grid.map(usize::from)) as f32 / f32::from(grid[1]);
    world.get_resource_or_init::<FileRequests>().blocks.push.insert(e, Push { scale_y, velocity: 5.0 });
    ctx::invoke(world, e, crate::deployable::Timer::Signs(super::Timer::SculptureResetBlock), 3.0);
}

/// port: BaseSculpture.ResetBlockExcludeLayers
#[crate::probe::hit]
pub fn reset_block_exclude_layers(world: &mut World, e: Entity) {
    if let Some(p) = world.get_resource_mut::<FileRequests>().and_then(|f| f.into_inner().blocks.push.get_mut(&e)) {
        p.velocity = 0.25;
    }
}

/// Drops what is kept for a sculpture that is gone.
pub(super) fn forget_dead(world: &mut World) {
    let Some(files) = world.get_resource::<FileRequests>() else { return };
    let dead: Vec<Entity> = files.blocks.marched.keys().chain(files.blocks.push.keys()).copied().filter(|&e| world.get_entity(e).is_err()).collect();
    let blocks = &mut world.resource_mut::<FileRequests>().into_inner().blocks;
    for e in dead {
        blocks.marched.remove(&e);
        blocks.push.remove(&e);
    }
}

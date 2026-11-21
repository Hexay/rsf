//! `BaseSculpture`'s weaver sync var (`crc`), dirty queue, grid bounds and push-collider reset
//! (BaseSculpture.cs:20-120, 311-405, 770-952). The SDF voxels and marching cubes are not
//! simulated. Breadth pass: unwired; the RPCs are `signs::signage`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

/// `BaseSculpture`'s server fields.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Sculpture {
    pub crc: u32,
    pub dirty: bool,
    pub grid_resolution: [i32; 3],
    pub grid_offset: Vec3,
    pub grid_scale: f32,
    /// `sharedMeshCollider.excludeLayers`.
    pub exclude_layers: i32,
    /// `playerPushTrigger.pushVelocity`.
    pub push_velocity: f32,
    pub has_mesh_collider: bool,
}

impl Default for Sculpture {
    fn default() -> Self {
        Self {
            crc: 0,
            dirty: false,
            grid_resolution: [32; 3],
            grid_offset: Vec3::ZERO,
            grid_scale: 0.0,
            exclude_layers: 0,
            push_velocity: 0.0,
            has_mesh_collider: true,
        }
    }
}

/// `BaseSculpture.ServerUpdateProcessQueue` (a ListHashSet: insertion order, no repeats).
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct SculptureQueue(pub Vec<Entity>);

/// port: BaseSculpture.get_GridBounds — `(center, size)`.
#[crate::probe::hit]
pub fn grid_bounds(s: &Sculpture) -> (Vec3, Vec3) {
    let [x, y, z] = s.grid_resolution;
    let center = v3(-s.grid_offset.x * s.grid_scale, -s.grid_offset.y * s.grid_scale, -s.grid_offset.z * s.grid_scale);
    (center, v3(x as f32 * s.grid_scale, y as f32 * s.grid_scale, z as f32 * s.grid_scale))
}

/// port: BaseSculpture.MarkServerSculptureDirty
#[crate::probe::hit]
pub fn mark_server_sculpture_dirty(world: &mut World, e: Entity) {
    let Some(mut s) = world.get_mut::<Sculpture>(e) else { return };
    if s.dirty {
        return;
    }
    s.dirty = true;
    let mut q = world.get_resource_or_insert_with(SculptureQueue::default);
    if !q.0.contains(&e) {
        q.0.push(e);
    }
}

/// port: BaseSculpture.ResetBlockExcludeLayers — with a mesh collider: no exclusions, push 0.25.
#[crate::probe::hit]
pub fn reset_block_exclude_layers(s: &mut Sculpture) {
    if s.has_mesh_collider {
        s.exclude_layers = 0;
        s.push_velocity = 0.25;
    }
}

/// port: BaseSculpture.ResetSet — one additive AABB mod over the single chunk, all chunks
/// regenerated. TODO(exact): SDFSet is not modelled; a no-op here.
#[crate::probe::hit]
pub fn reset_set(_s: &mut Sculpture) {}

/// port: BaseSculpture.__GetWeaverID
#[crate::probe::hit]
pub fn weaver_id(name: &str) -> u8 {
    if name == "crc" { 0 } else { u8::MAX }
}

/// port: BaseSculpture.WriteSyncVar — `crc` (id 0) as a u32; other ids are `BaseEntity`'s (none).
// TODO(exact): `global.developer > 2` logs the write.
#[crate::probe::hit]
pub fn write_sync_var(s: &Sculpture, id: u8, out: &mut Vec<u8>) -> bool {
    if id != 0 {
        return false;
    }
    out.extend_from_slice(&s.crc.to_le_bytes());
    true
}

/// port: BaseSculpture.WriteAutoSaveSyncVars
#[crate::probe::hit]
pub fn write_auto_save_sync_vars(s: &Sculpture, out: &mut Vec<u8>) {
    write_sync_var(s, 0, out);
}

/// port: BaseSculpture.AutoSaveSyncVars — `_autosaveBuffer` (grown, never shrunk) becomes
/// `baseEntity.syncVars` whole.
#[crate::probe::hit]
pub fn auto_save_sync_vars(s: &Sculpture, buffer: &mut Vec<u8>, msg: &mut ProtoEntity) -> bool {
    let mut w = Vec::new();
    write_auto_save_sync_vars(s, &mut w);
    if buffer.len() < w.len() {
        *buffer = vec![0; w.len()];
    }
    buffer[..w.len()].copy_from_slice(&w);
    if let Some(b) = msg.base_entity.as_deref_mut() {
        b.sync_vars = Some(buffer.clone());
    }
    true
}

/// port: BaseSculpture.ShouldInvalidateCache — `crc` does. TODO(exact): base ids.
#[crate::probe::hit]
pub fn should_invalidate_cache(id: u8) -> bool {
    id == 0
}

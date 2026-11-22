//! `BaseSculpture` server update flow (queue drain, file-storage store, push-collider resize) and
//! `SculptFormat` serialization, over sculpture_port's `Sculpture`. Breadth pass: unwired. The
//! SDF voxels, file storage and LZ4 are the host's ([`SculptureHost`]).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Sculpt;
use rsf_proto::generated::unityengine::Vector3;

use super::sculpture_port::{Sculpture, SculptureQueue, mark_server_sculpture_dirty, reset_set};

/// What a sculpture update needs beyond `Sculpture`'s fields.
pub trait SculptureHost {
    /// `SDFSet.Chunks[0]`'s flat voxel bytes.
    fn sdf_bytes(&self, e: Entity) -> Vec<u8>;
    /// `SDFSet.GetMaxYLayer()`
    fn sdf_max_y_layer(&self, e: Entity) -> i32;
    /// `LZ4Codec.Encode` — TODO(exact): no LZ4 codec in rsf-server.
    fn lz4_encode(&self, bytes: &[u8]) -> Vec<u8>;
    /// `FileStorage.server.Remove(crc, sculpt, net.ID)`
    fn file_remove(&mut self, crc: u32, owner: u64);
    /// `FileStorage.server.Store(bytes, sculpt, net.ID)`: the new crc.
    fn file_store(&mut self, bytes: Vec<u8>, owner: u64) -> u32;
    /// `EnqueueMarchingCubesUpdate` (mesh regeneration; no server state).
    fn enqueue_marching_cubes(&mut self, e: Entity);
    /// `playerPushCollider.transform.localScale.y = y`; false without a push collider.
    fn set_push_collider_scale_y(&mut self, e: Entity, y: f32) -> bool;
    /// `Invoke(ResetBlockExcludeLayers, delay)`
    fn invoke_reset_block_exclude_layers(&mut self, e: Entity, delay: f32);
    /// `SV_SyncVarSend(__GetWeaverID("crc"))`
    fn sync_var_send_crc(&mut self, e: Entity);
    fn net_id(&self, e: Entity) -> u64;
}

/// port: BaseSculpture.set_crc — stores and sends the weaver sync var.
#[crate::probe::hit]
pub fn set_crc(world: &mut World, host: &mut dyn SculptureHost, e: Entity, value: u32) {
    if let Some(mut s) = world.get_mut::<Sculpture>(e) {
        s.crc = value;
    }
    host.sync_var_send_crc(e);
}

/// port: BaseSculpture.get_GridResolution
#[crate::probe::hit]
pub fn grid_resolution(s: &Sculpture) -> [i32; 3] {
    s.grid_resolution
}

/// port: BaseSculpture.ServerInit (after base) — a sculpture without a stored file starts reset and dirty.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(mut s) = world.get::<Sculpture>(e).cloned() else { return };
    if s.crc == 0 {
        reset_set(&mut s);
        world.entity_mut(e).insert(s);
        mark_server_sculpture_dirty(world, e);
    }
}

/// port: BaseSculpture.InitShared (after base) — the generation meshes over `GridBounds` (engine)
/// and one SDF chunk of `gridResolution` at the origin: its (origin, size).
#[crate::probe::hit]
pub fn init_shared(s: &Sculpture) -> ([i32; 3], [i32; 3]) {
    ([0; 3], s.grid_resolution)
}

/// port: BaseSculpture.Save — base only.
#[crate::probe::hit]
pub fn save() {}

/// port: BaseSculpture.ProcessSculptureUpdates — every queued sculpture's `ServerSculptureUpdate`, then the queue clears.
#[crate::probe::hit]
pub fn process_sculpture_updates(world: &mut World, host: &mut dyn SculptureHost) {
    let queue = world.get_resource::<SculptureQueue>().map(|q| q.0.clone()).unwrap_or_default();
    if queue.is_empty() {
        return;
    }
    for e in queue {
        if world.get_entity(e).is_ok() {
            server_sculpture_update(world, host, e);
        }
    }
    if let Some(mut q) = world.get_resource_mut::<SculptureQueue>() {
        q.0.clear();
    }
}

/// port: BaseSculpture.ServerSculptureUpdate — serialize, re-mesh, replace the stored file (new
/// crc), resize the push collider, clean.
#[crate::probe::hit]
pub fn server_sculpture_update(world: &mut World, host: &mut dyn SculptureHost, e: Entity) {
    let Some(s) = world.get::<Sculpture>(e).cloned() else { return };
    let owner = host.net_id(e);
    let sculpt = serialize_to_sculpt(&s, host.sdf_bytes(e), owner);
    host.enqueue_marching_cubes(e);
    // TODO(exact): an encode error leaves an empty stream here; vanilla's ToProto cannot fail
    let stored = get_storage_ready_buffer(host, &rsf_proto::Message::to_bytes(&sculpt).unwrap_or_default());
    host.file_remove(s.crc, owner);
    let crc = host.file_store(stored, owner);
    set_crc(world, host, e, crc);
    adjust_colliders_for_player_intersection(world, host, e);
    if let Some(mut s) = world.get_mut::<Sculpture>(e) {
        s.dirty = false;
    }
}

/// port: BaseSculpture.AdjustCollidersForPlayerIntersection — the push collider spans the
/// filled height; the mesh collider ignores players (0x1000) for 3 s, pushing at 5.
#[crate::probe::hit]
pub fn adjust_colliders_for_player_intersection(world: &mut World, host: &mut dyn SculptureHost, e: Entity) {
    let Some(res_y) = world.get::<Sculpture>(e).map(|s| s.grid_resolution[1]) else { return };
    let y = host.sdf_max_y_layer(e) as f32 / res_y as f32;
    if !host.set_push_collider_scale_y(e, y) {
        return;
    }
    if let Some(mut s) = world.get_mut::<Sculpture>(e) {
        s.exclude_layers |= 0x1000;
        s.push_velocity = 5.0;
    }
    host.invoke_reset_block_exclude_layers(e, 3.0);
}

/// port: SculptFormat.SerializeToSculpt — bounds (the grid resolution), the voxel bytes, the owner.
#[crate::probe::hit]
pub fn serialize_to_sculpt(s: &Sculpture, voxels: Vec<u8>, owner: u64) -> Sculpt {
    let [x, y, z] = s.grid_resolution;
    Sculpt { bounds: Vector3 { x: x as f32, y: y as f32, z: z as f32 }, data: Some(voxels), owner_id: NetworkableId(owner) }
}

/// port: SculptFormat.GetStorageReadyBuffer — the serialized stream, LZ4-encoded.
#[crate::probe::hit]
pub fn get_storage_ready_buffer(host: &dyn SculptureHost, stream: &[u8]) -> Vec<u8> {
    host.lz4_encode(stream)
}

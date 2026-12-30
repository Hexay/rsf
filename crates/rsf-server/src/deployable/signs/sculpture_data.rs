//! A sculpture's carved block: queued when sent, placed or loaded (`BaseSculpture.ServerUpdateProcessQueue`), then stored as
//! an LZ4 `Sculpt` whose crc is the sculpture's one sync var; and `AssociatedSculptureStorage`, which keeps it for a picked-up
//! item. Its crc is its record's `baseSculpture`. What the block is to the physics: `sculpture_mesh`.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_deploy::{lz4net, sculpt};
use rsf_proto::Limits;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseSculpture, Entity as ProtoEntity, Sculpt};
use rsf_proto::generated::unityengine::Vector3;

use super::sculpture_mesh;
use crate::deployable::ctx;
use crate::entity::file_request::FileRequests;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::{associated, file_storage, held_port, sync_vars};
use crate::item::Item;

/// `SculptFormat._decompressArr`
const DECODED_MAX: usize = 81_920;
/// `gridResolution`, not in entities.json: `rsf-assets-scan <Bundles> --prefab <path> --fields 6000`.
const STONE: (&str, [u16; 3]) = ("/sculpture.rock.deployed.prefab", [30, 36, 30]);
const ICE_GRID: [u16; 3] = [32, 40, 32];
/// `AssociatedSculptureStorage.Crc` before it is set.
const NO_CRC: u32 = u32::MAX;

pub(super) fn is_sculpture(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "BaseSculpture")
}

pub(super) fn is_stone(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.path.to_ascii_lowercase().ends_with(STONE.0))
}

pub(super) fn grid(world: &World, e: Entity) -> [u16; 3] {
    if is_stone(world, e) { STONE.1 } else { ICE_GRID }
}

fn full_block(world: &World, e: Entity) -> Vec<u8> {
    sculpt::full_block(grid(world, e).map(usize::from))
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

pub(super) fn crc_of(world: &World, e: Entity) -> u32 {
    sync_vars::bytes(world, e).and_then(|b| b.get(..4)?.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// port: BaseSculpture.set_crc — sent at once, not packed.
#[crate::probe::hit]
fn set_crc(world: &mut World, e: Entity, crc: u32) {
    if let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_mut()) {
        b.sync_vars = Some(crc.to_le_bytes().to_vec());
    }
    sync_vars::send_now(world, e, 0, layout);
}

/// port: BaseSculpture.MarkServerSculptureDirty — with the voxels it has now; a queued one keeps its place.
#[crate::probe::hit]
fn mark_server_sculpture_dirty(world: &mut World, e: Entity, cells: Vec<u8>) {
    let mut files = world.get_resource_or_init::<FileRequests>();
    match files.sculpts.iter_mut().find(|(q, _)| *q == e) {
        Some(queued) => queued.1 = cells,
        None => files.sculpts.push((e, cells)),
    }
}

/// port: BaseSculpture.ServerInit — a new one is an uncarved block.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !is_sculpture(world, e) || crc_of(world, e) != 0 {
        return;
    }
    if let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_mut()) {
        b.sync_vars = Some(vec![0; 4]);
    }
    let cells = full_block(world, e);
    mark_server_sculpture_dirty(world, e, cells);
}

/// port: SculptFormat.LoadDisposableSculptFromStorage(ArraySegment) —`None` where vanilla's LZ4 or protobuf decoder throws.
#[crate::probe::hit(vector = skip("no world"))]
pub(super) fn load_from_storage(block: &[u8]) -> Option<Sculpt> {
    rsf_net::NetReader::new(&lz4net::decode(block, DECODED_MAX)?).proto::<Sculpt>(Limits::rpc()).ok()
}

fn stored_cells(world: &mut World, e: Entity, crc: u32) -> Option<Vec<u8>> {
    let block = file_storage::get(world, e, crc, Kind::Sculpt as u8, 0).filter(|b| !b.is_empty())?;
    load_from_storage(&block)?.data
}

/// `SDFChunk.CopyFromByteArray`, then `MarkServerSculptureDirty`: voxels of another size are dropped, but it is stored again.
pub(super) fn carve(world: &mut World, e: Entity, cells: Vec<u8>) {
    let size: usize = grid(world, e).map(usize::from).iter().product();
    if cells.len() == size {
        return mark_server_sculpture_dirty(world, e, cells);
    }
    tracing::error!("Trying to load non-matching sized grid");
    let now = current_cells(world, e);
    mark_server_sculpture_dirty(world, e, now);
}

/// `SDFSet.Chunks[0].DataArray`: what is queued, else what is stored.
pub(super) fn current_cells(world: &mut World, e: Entity) -> Vec<u8> {
    let queued = world.get_resource::<FileRequests>().and_then(|f| f.sculpts.iter().find(|(q, _)| *q == e)).map(|q| q.1.clone());
    let crc = crc_of(world, e);
    queued.or_else(|| stored_cells(world, e, crc)).unwrap_or_else(|| full_block(world, e))
}

/// port: SculptFormat.SerializeToSculpt
/// port: SculptFormat.GetStorageReadyBuffer
#[crate::probe::hit]
pub(super) fn storage_block(world: &World, e: Entity, cells: Vec<u8>) -> Option<Vec<u8>> {
    let [x, y, z] = grid(world, e).map(f32::from);
    let sculpt = Sculpt { bounds: Vector3 { x, y, z }, data: Some(cells), owner_id: NetworkableId(ctx::net_id(world, e)) };
    Some(lz4net::encode(&rsf_proto::Message::to_bytes(&sculpt).ok()?))
}

/// port: BaseSculpture.ProcessSculptureUpdates — ServerMgr.Update, every frame.
#[crate::probe::hit]
pub fn process_sculpture_updates(world: &mut World) {
    let Some(mut files) = world.get_resource_mut::<FileRequests>().filter(|f| !f.sculpts.is_empty()) else { return };
    let queued = std::mem::take(&mut files.sculpts);
    sculpture_mesh::forget_dead(world);
    for (e, cells) in queued {
        if world.get_entity(e).is_ok() {
            server_sculpture_update(world, e, cells);
        }
    }
}

/// port: BaseSculpture.ServerSculptureUpdate
#[crate::probe::hit]
fn server_sculpture_update(world: &mut World, e: Entity, cells: Vec<u8>) {
    let Some(block) = storage_block(world, e, cells.clone()) else { return };
    sculpture_mesh::enqueue(world, e);
    let old = crc_of(world, e);
    file_storage::remove(world, e, old, Kind::Sculpt);
    let crc = file_storage::store(world, e, &block, Kind::Sculpt, 0);
    set_crc(world, e, crc);
    sculpture_mesh::adjust_colliders_for_player_intersection(world, e, &cells);
}

/// port: BaseSculpture.OnSyncVar_crc — the boot's sculptures: the stored block, or an uncarved one, stored once more.
#[crate::probe::hit]
fn on_sync_var_crc(world: &mut World, e: Entity, crc: u32) {
    match stored_cells(world, e, crc) {
        Some(cells) => carve(world, e, cells),
        None => {
            tracing::warn!("[SCULPTING] ({}) Missing sculpt data on-disk for - fill with default", ctx::net_id(world, e));
            let cells = full_block(world, e);
            mark_server_sculpture_dirty(world, e, cells);
        }
    }
}

/// The saved sculptures among `es`. As for signs, without the save's files db nothing is touched.
pub(super) fn load_files(world: &mut World, es: &[(u64, Entity)]) {
    let carved: Vec<(Entity, u32)> =
        es.iter().filter(|&&(_, e)| is_sculpture(world, e)).map(|&(_, e)| (e, crc_of(world, e))).filter(|s| s.1 != 0).collect();
    if carved.is_empty() {
        return;
    }
    if !file_storage::is_complete(world) {
        file_storage::mark_incomplete(world);
        tracing::warn!("UPLOADED FILES MISSING: the save has {} sculptures, but it came without its sv.files.289.db", carved.len());
        return;
    }
    for (e, crc) in carved {
        on_sync_var_crc(world, e, crc);
    }
}

/// port: BaseSculpture.OnPickedUpPreItemMove
#[crate::probe::hit]
pub fn on_picked_up_pre_item_move(world: &mut World, sculpture: Entity, item: &mut Item) {
    let crc = crc_of(world, sculpture);
    if is_sculpture(world, sculpture) && crc != 0 {
        on_sculpture_pick_up(world, sculpture, crc, item);
    }
}

/// port: ItemModSculpture.OnSculpturePickUp
/// port: AssociatedSculptureStorage.InitFromSculpture
/// — no update of its own: the item's new owner sends the entity.
#[crate::probe::hit]
fn on_sculpture_pick_up(world: &mut World, sculpture: Entity, crc: u32, item: &mut Item) {
    let Some(storage) = associated::create(world, item) else { return };
    if let Some(mut r) = world.get_mut::<Restored>(storage) {
        r.0.base_sculpture = Some(Box::new(BaseSculpture { crc, ..Default::default() }));
    }
    file_storage::reassign_entity_id(world, sculpture, storage);
}

/// port: AssociatedSculptureStorage.Save
#[crate::probe::hit]
pub fn save_storage(_world: &World, _e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    msg.base_sculpture.get_or_insert_with(|| Box::new(BaseSculpture { crc: NO_CRC, ..Default::default() }));
}

/// port: BaseSculpture.OnDeployed — the block of `planner`'s item, or an uncarved one.
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, sculpture: Entity, planner: Entity) {
    if !is_sculpture(world, sculpture) {
        return;
    }
    let storage = held_port::get_item(world, planner).and_then(|i| associated::entity_of(world, i));
    let kept = storage.map(|s| (s, world.get::<Restored>(s).and_then(|r| r.0.base_sculpture.as_ref()).map_or(NO_CRC, |b| b.crc)));
    let mut cells = None;
    if let Some((storage, crc)) = kept {
        set_crc(world, sculpture, crc);
        file_storage::reassign_entity_id(world, storage, sculpture);
        cells = stored_cells(world, sculpture, crc);
        if cells.is_none() {
            tracing::error!("[SCULPT] Missing sculpt data on-disk - fill with default");
        }
    }
    let cells = cells.unwrap_or_else(|| full_block(world, sculpture));
    carve(world, sculpture, cells);
}

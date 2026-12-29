//! `MapEntity`: the fog and paint images its owner uploads, by FileStorage id (`entity::file_storage`).

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_net::{BYTES_MAX, NetReader, RpcMessage};
use rsf_proto::generated::protobuf::MapEntity as Images;

use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::{NetIndex, file_storage, net_cache};
use crate::rpc_surface::dispatch;

/// `MapEntity.ImageUpdate`.
pub const IMAGE_UPDATE: u32 = 1_443_560_440;
/// `new uint[1]`, `new uint[144]`.
const FOG: usize = 1;
const PAINT: usize = 144;

/// port: MapEntity.Load — `fogImages` and `paintImages`: a record's list counts only at the array's length.
#[crate::probe::hit]
pub fn images(world: &World, map: Entity) -> Images {
    if let Some(images) = world.resource::<NetIndex>().1.map_images.get(&map) {
        return (**images).clone();
    }
    let record = world.get::<Restored>(map).and_then(|r| r.0.map_entity.as_deref());
    let list = |of: fn(&Images) -> &Vec<u32>, n: usize| record.map(of).filter(|l| l.len() == n).cloned().unwrap_or_else(|| vec![0; n]);
    Images { fog_images: list(|m| &m.fog_images, FOG), paint_images: list(|m| &m.paint_images, PAINT) }
}

/// port: MapEntity.ImageUpdate
#[crate::probe::hit]
pub fn image_update(world: &mut World, player: Entity, map: Entity, msg: &RpcMessage) -> Result<(), RpcError> {
    let Some(decl) = dispatch::decl_for(world, map, msg.name_id) else { return Ok(()) };
    if !dispatch::conditions(world, player, map, decl, msg)? {
        return Ok(());
    }
    let kick = || RpcError::InHandler("ImageUpdate");
    let mut r = NetReader::new(&msg.args);
    let kind = r.u8().map_err(|_| kick())?;
    let index = r.u8().map_err(|_| kick())?;
    let part = u32::from(kind) * 1000 + u32::from(index);
    let index = usize::from(index);
    let crc = r.u32().map_err(|_| kick())?;
    let mut images = images(world, map);
    let slot = match kind {
        0 => Some(images.fog_images.get_mut(index).ok_or_else(kick)?),
        1 => Some(images.paint_images.get_mut(index).ok_or_else(kick)?),
        _ => None,
    };
    if slot.as_ref().is_some_and(|s| **s == crc) {
        return Ok(());
    }
    let Some(png) = r.game_bytes(BYTES_MAX).map_err(|_| kick())? else { return Ok(()) };
    file_storage::remove_entity_num(world, map, part);
    let stored = file_storage::store(world, map, png, Kind::Png, part);
    if let Some(slot) = slot {
        *slot = stored;
        world.resource_mut::<NetIndex>().1.map_images.insert(map, Box::new(images));
    }
    net_cache::invalidate(world, map);
    Ok(())
}

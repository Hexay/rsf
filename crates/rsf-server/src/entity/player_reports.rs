//! What a client reports of itself: its performance and its fog-of-war images. Nothing is sent back; a malformed
//! one is the handler's kick.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PerformanceReport;

use super::rpc_server::RpcError;

const FOG_IMAGES: u8 = 16;
const FOG_IMAGE_BYTES: u32 = 5000;

/// port: BasePlayer.PerformanceReport — the report itself only goes to the log or RCON.
#[crate::probe::hit]
pub fn performance_report(_world: &mut World, _player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    read.game_string(256)?;
    read.game_proto::<PerformanceReport>(Limits::rpc())?;
    Ok(())
}

/// port: BasePlayer.FogImageUpdate — the reads of an image that is forced or not the one held.
/// TODO(exact): the image isn't stored (`loading::enter_game_of` sends zeros), so the one held is always 0.
#[crate::probe::hit]
pub fn fog_image_update(_world: &mut World, _player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let force = read.u8()? != 0;
    let index = read.u8()?;
    let crc = read.u32()?;
    if read.u32()? > 32 {
        return Ok(());
    }
    let listed = index < FOG_IMAGES;
    if !force && !listed {
        return Err(RpcError::Read);
    }
    if (force || crc != 0) && read.game_bytes(FOG_IMAGE_BYTES)?.is_some() && !listed {
        return Err(RpcError::Read);
    }
    Ok(())
}

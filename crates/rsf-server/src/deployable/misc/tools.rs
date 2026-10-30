//! Held tools whose calls only touch their own item: the cassette recorder, the instant camera.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{self, Rpc};
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::item::Item;

/// `HeldEntity.GetItem()`: the owner's item behind a held entity.
pub fn owner_item(world: &World, held: Entity) -> Option<&Item> {
    let uid = world.get::<Held>(held)?.item_uid;
    world.get::<PlayerInventory>(owner_player(world, held)?)?.containers.item(uid)
}

/// port: RecorderTool.OnCassetteRecordingEnded — the cassette in the recorder's slot takes the
/// player's "recorded" ownership; with no cassette `contents.itemList[0]` throws (the kick).
pub fn cassette_recording_ended(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(item) = owner_item(world, rpc.target) else {
        return Ok(());
    };
    if item.contents.as_ref().is_none_or(|c| c.items.is_empty()) {
        return Err(rpc.err());
    }
    Ok(())
}

/// port: RecorderTool.Server_TogglePlaying — `On` from the byte (`ReadByte`: −1 past the end).
pub fn recorder_toggle_playing(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.args.first() == Some(&1);
    ctx::set(world, rpc.target, crate::base::flags::ON, on);
    Ok(())
}

/// port: InstantCameraTool.TakePhoto — up to the image checks: `BytesWithSize` gives null for an
/// empty, oversized or short array, whose `Length` throws (the kick). A JPG the client could
/// send is never valid here (no image decoding): nothing is created.
pub fn take_photo(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if owner_item(world, rpc.target).is_none_or(|i| i.condition.is_some_and(|(c, _)| c <= 0.0)) {
        return Ok(());
    }
    let mut r = rpc.read();
    let size = r.u32().unwrap_or(0) as usize;
    if size == 0 || size > 10_485_760 || size > r.remaining() {
        return Err(rpc.err());
    }
    rpc.reject("TakePhoto: image not validated");
    Ok(())
}

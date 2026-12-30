//! `PaintedItemStorageEntity`: what a player painted on a piece of clothing or armour (`ItemModPaintable`). Its fields are its
//! record's `paintedItem`.

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PaintedItem};

use super::access;
use super::signage::bytes_or_null;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::{file_storage, held};
use crate::item::Item;

const WEAR: usize = 2;

/// port: PaintedItemStorageEntity.Server_UpdateImage — a PNG of at most 512 x 512, or none, on an item its owner carries but
/// doesn't wear; a new picture costs 0.25 condition.
#[crate::probe::hit]
pub fn update_image(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    // `OwnerID`, which `ItemModAssociatedEntity.UpdateParent` keeps as the parent player's. TODO(exact): it isn't saved.
    if crate::children::parent_of(world, e) != Some(player) {
        rpc.reject("OwnerID");
        return Ok(());
    }
    let id = ctx::net_id(world, e);
    let Some(inv) = world.get::<PlayerInventory>(player) else { return Ok(()) };
    let stores = |i: &&Item| i.instance_data.as_ref().is_some_and(|d| d.sub_entity.0 == id);
    if inv.containers.0[WEAR].items.iter().any(|i| stores(&i)) {
        rpc.reject("worn");
        return Ok(());
    }
    let item = inv.containers.0.iter().flat_map(|c| &c.items).find(stores);
    let Some(uid) = item.filter(|i| !i.is_broken()).map(|i| i.uid) else {
        rpc.reject("no such item, or broken");
        return Ok(());
    };
    let image = bytes_or_null(&mut rpc.read(), rpc)?;
    if image.as_ref().is_some_and(|png| !access::is_valid_png(png, 512, 512)) {
        rpc.reject("IsValidPNG");
        return Ok(());
    }
    let old = world.get::<Restored>(e).and_then(|r| r.0.painted_item.as_deref()).map_or(0, |p| p.image_crc);
    let crc = file_storage::replace(world, e, old, image.as_deref(), Kind::Png, 0);
    if image.is_some() && crc != old {
        held::item_lose_condition(world, player, uid, 0.25);
    }
    let editor = image.map(|_| ctx::userid(world, player));
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        let p = r.0.painted_item.get_or_insert_with(Default::default);
        p.image_crc = crc;
        p.edited_by = editor.unwrap_or(p.edited_by);
    }
    ctx::update(world, e);
    Ok(())
}

/// port: PaintedItemStorageEntity.Save
#[crate::probe::hit]
pub fn save(_world: &World, _e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    msg.painted_item.get_or_insert_with(|| Box::new(PaintedItem::default()));
}

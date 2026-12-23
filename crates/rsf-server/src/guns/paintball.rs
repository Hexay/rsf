//! `PaintballGun`: the owner's paintball colour stamped on the item each time it is drawn, and the
//! colour a player picks. The gun's `currentPaintballColor` is its item's `instanceData.dataInt`:
//! vanilla writes both together.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_proto::generated::protobuf::ItemInstanceData;

use crate::deployable::ctx::{self, Args};
use crate::entity::held::{Held, entity_flags, owner_player};
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::gather::give::{GiveReason, create, give_item};
use crate::guns::magazine::{Magazine, set_ammo_count};
use crate::item::Item;
use crate::item::moves::{BELT, WEAR};
use crate::math::cast::MonoClamp;

/// PaintballColorLookup's `colors.Length` and items (`paintballgun`, `paintballoveralls.suit`).
const COLORS: i32 = 5;
pub(crate) const GUN_ITEM: i32 = -707_792_719;
pub(crate) const OVERALLS_ITEM: i32 = -1_014_934_560;

fn clamp_color(color: i32) -> i32 {
    color.mono_clamp(0, COLORS - 1)
}

fn set_color(item: &mut Item, color: i32) {
    item.instance_data.get_or_insert_with(|| Box::new(ItemInstanceData::default())).data_int = color;
}

/// port: PaintballGun.OnHeldChanged — drawn (`Deployed`) with an owner: the item's
/// `instanceData.dataInt` = the owner's colour, `MarkDirty`, then
/// `ClientRPC_ReceivePaintballColorChanged(int)` to the network group.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, e: Entity) {
    let Some(h) = world.get::<Held>(e) else { return };
    let (held, uid) = (h.flags & entity_flags::HELD != 0, h.item_uid);
    if !held || !ctx::is(world, e, "PaintballGun") {
        return;
    }
    let Some(owner) = owner_player(world, e) else { return };
    let color = world.get::<Player>(owner).map_or(0, |p| p.paintball_color);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(owner)
        && let Some((c, i)) = inv.containers.find(uid)
    {
        let top = &mut inv.containers.0[c];
        set_color(&mut top.items[i], color);
        top.dirty = true;
    }
    ctx::rpc_group(world, e, "ClientRPC_ReceivePaintballColorChanged", Args::new().i32(color));
}

/// port: PaintballGun.Server_PaintballColorChanged (guard IsActiveItem) — the player's new colour;
/// the loaded paintballs, of the old one, go back to the inventory.
#[crate::probe::hit]
pub fn color_changed(world: &mut World, player: Entity, gun: Entity, args: &[u8]) -> Result<(), RpcError> {
    let picked = NetReader::new(args).i32().map_err(|_| RpcError::InHandler("Server_PaintballColorChanged"))?;
    let uid = world.get::<Held>(gun).map_or(0, |h| h.item_uid);
    let item = world.get::<PlayerInventory>(player).and_then(|inv| inv.containers.item(uid));
    let current = item.and_then(|i| i.instance_data.as_ref()).map_or(0, |d| d.data_int);
    if picked == current {
        return Ok(());
    }
    update_player_color(world, player, clamp_color(picked));
    if let Some(m) = world.get::<Magazine>(gun).copied().filter(|m| m.contents > 0) {
        if let Some(ammo) = create(world, m.ammo_type, m.contents) {
            give_item(world, player, ammo, GiveReason::Generic);
        }
        set_ammo_count(world, gun, 0);
    }
    ctx::update_now(world, gun);
    crate::item::removes::do_removes(world);
    server_update(world, player);
    Ok(())
}

/// port: BasePlayer.Server_UpdatePaintballColor — on the active paintball gun's item and every worn
/// paintball suit, then `Server_SendPaintballColorUpdate`.
#[crate::probe::hit]
fn update_player_color(world: &mut World, player: Entity, new_color: i32) {
    let color = clamp_color(new_color);
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.paintball_color = color;
    }
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        let active = inv.active_item;
        for (c, uid, id) in [(BELT, Some(active), GUN_ITEM), (WEAR, None, OVERALLS_ITEM)] {
            let top = &mut inv.containers.0[c];
            let mut found = false;
            for item in top.items.iter_mut().filter(|i| i.itemid == id && uid.is_none_or(|u| i.uid == u)) {
                set_color(item, color);
                found = true;
            }
            top.dirty |= found;
        }
    }
    ctx::rpc_player(world, player, player, "Client_ReceivePaintballColorUpdate", Args::new().i32(color));
    ctx::update(world, player);
}

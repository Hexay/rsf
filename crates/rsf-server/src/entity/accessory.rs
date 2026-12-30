//! Charms: `PlayerInventory.UpdateAccessoryOnItem` puts a Steam accessory on a gun or takes it off.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader, RpcMessage};

use super::inventory::PlayerInventory;
use super::rpc_server::RpcError;
use super::{NetId, NetIndex};
use crate::item::{Item, ItemContainer};
use crate::loot::nested::holder_mut;
use crate::rpc_surface::dispatch;
use crate::truth::ItemDefinitions;

const METHOD: &str = "UpdateAccessoryOnItem";

/// `PlayerInventory`'s call on the player itself; `false` when `msg` is another one.
pub fn on_rpc(world: &mut World, player: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, player, msg.name_id).filter(|d| d.method == METHOD) else { return Ok(false) };
    if dispatch::conditions(world, player, player, decl, msg)? {
        update_accessory_on_item(world, player, &msg.args).map_err(|_| RpcError::InHandler(METHOD))?;
    }
    Ok(true)
}

/// port: PlayerInventory.UpdateAccessoryOnItem — args `ItemID, Int32 accessory` (0: off).
#[crate::probe::hit]
pub fn update_accessory_on_item(world: &mut World, player: Entity, args: &[u8]) -> Result<(), NetError> {
    if crate::combat::wounded::is_wounded(world, player) || super::flags_port::is_transferring(world, player) {
        return Ok(());
    }
    let mut r = NetReader::new(args);
    let (uid, accessory) = (r.u64()?, r.i32()?);
    if accessory != 0 && !owns_accessory(accessory) {
        tracing::debug!(target: "rsf_server::validate", "{METHOD}: accessory {accessory} not owned");
        return Ok(());
    }
    let id = i64::from(accessory).cast_unsigned();
    if let Some(held) = edit_item(world, player, uid, |i| i.set_attachment(id))
        && let Some(held) = world.resource::<NetIndex>().0.get(&NetId(held)).copied()
    {
        super::hierarchy_port::on_attachment_changed(world, held, 0, id);
        crate::deployable::ctx::update(world, held);
    }
    Ok(())
}

/// `CheckSkinOwnership` of an `AccessoryItem`: build 26139947's 14 have neither a `DlcItem` nor an
/// `UnlockedViaSteamItem`, so only the Steam inventory grants one. TODO(exact): `SteamInventory.Items` and a
/// developer's `client.skins_access`; nobody owns any here.
const fn owns_accessory(_id: i32) -> bool {
    false
}

/// `FindItemByUID` (main, belt, wear, the open loot), `edit` and `MarkDirty` on an item that takes accessories: its
/// `heldEntity`'s id, 0 without one.
fn edit_item(world: &mut World, player: Entity, uid: u64, edit: impl Fn(&mut Item)) -> Option<u64> {
    let supports: Vec<i32> = world.resource::<ItemDefinitions>().iter().filter(|d| d.supports_accessories).map(|d| d.itemid).collect();
    // The item was found (outer), and takes accessories (inner).
    let apply = |c: &mut ItemContainer| -> Option<Option<u64>> {
        let holder = holder_mut(c, uid)?;
        let i = holder.find(uid)?;
        if !supports.contains(&holder.items[i].itemid) {
            return Some(None);
        }
        edit(&mut holder.items[i]);
        let held = holder.items[i].held_entity;
        holder.dirty = true;
        c.dirty = true;
        Some(Some(held))
    };
    if let Some(found) = world.get_mut::<PlayerInventory>(player)?.containers.0.iter_mut().find_map(&apply) {
        return found;
    }
    let source = crate::loot::deposit::open_loot(world, player)?;
    let held = apply(&mut *crate::loot::source::get_mut(world, player, source)?)??;
    crate::deployable::farm::bench::loot_dirty(world, source);
    Some(held)
}

//! Liquid vessels: `BaseLiquidVessel` held entities (water jug, bottles) and drinking an item's
//! contents (`ItemModConsumeContents`). Filling from the world or a `LiquidContainer`
//! (`FillCheck`) and `ThrowContents` are not ported.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use crate::entity::held::{Held, entity_flags};
use crate::entity::rpc::rpc_to_group;
use crate::entity::rpc_server::RpcError;
use crate::entity::{Networkable, inventory::PlayerInventory};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

fn is_vessel(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("BaseLiquidVessel"))
}

fn rpc_id(world: &World, name: &str) -> u32 {
    world.resource::<StringPool>().get(name)
}

/// port: BaseLiquidVessel.OnHeldChanged — a disabled (holstered) vessel stops filling:
/// `CLIENT_StopFillingSounds` to its group. Vessels without a lid (buckets) spilling on holster
/// are not ported.
pub fn on_held_changed(world: &mut World, e: Entity) {
    let disabled = world.get::<Held>(e).is_some_and(|h| h.flags & entity_flags::DISABLED != 0);
    if disabled && is_vessel(world, e) {
        stop_filling(world, e);
    }
}

/// port: BaseLiquidVessel.StopFilling (`CancelInvoke(FillCheck)`: no fill loop to cancel).
fn stop_filling(world: &mut World, e: Entity) {
    let id = rpc_id(world, "CLIENT_StopFillingSounds");
    rpc_to_group(world, e, id, Vec::new());
}

/// The vessels' `[RPC_Server]`s; `false` for another target or RPC.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if !is_vessel(world, target) {
        return Ok(false);
    }
    let owned = crate::entity::held::owner_player(world, target) == Some(player);
    if msg.name_id == rpc_id(world, "DoDrink") {
        let item = world.get::<Held>(target).map(|h| h.item_uid);
        let active = world.get::<PlayerInventory>(player).map(|i| i.active_item);
        if owned && item.is_some() && item == active {
            drink(world, player, item.unwrap_or_default());
            crate::entity::inventory::server_update(world, player);
        }
        return Ok(true);
    }
    if msg.name_id == rpc_id(world, "SendFilling") {
        // StartFilling opens with StopFilling; its fill loop (FillCheck) is not ported.
        if owned {
            stop_filling(world, target);
        }
        return Ok(true);
    }
    Ok(false)
}

/// port: ItemModConsumeContents.DoAction / BaseLiquidVessel.DoDrink — the first item in the
/// vessel's contents whose `ItemModConsume` can act is consumed (`item_mod::consume_content`).
pub fn drink(world: &mut World, player: Entity, vessel: u64) {
    if !crate::item_mod::can_consume(world, player) {
        return;
    }
    let contents: Vec<(u64, i32)> = world
        .get::<PlayerInventory>(player)
        .and_then(|i| i.containers.item(vessel))
        .and_then(|i| i.contents.as_deref())
        .map(|c| c.items.iter().map(|i| (i.uid, i.itemid)).collect())
        .unwrap_or_default();
    let consumable = |world: &World, itemid: i32| {
        world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.consume.clone())
    };
    for (uid, itemid) in contents {
        if let Some(def) = consumable(world, itemid) {
            crate::item_mod::consume_content(world, player, vessel, uid, &def);
            return;
        }
    }
}

//! Liquid vessels: `BaseLiquidVessel` held entities (water jug, bottles, bucket) — drinking an
//! item's contents (`ItemModConsumeContents`), filling (`fill`), throwing (`throw`) — and the
//! world's water (`water`: what a point holds, `BasePlayer.SV_Drink`).

pub mod fill;
pub mod splash;
pub mod throw;
pub mod water;
pub mod weapon;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use crate::entity::held::{Held, entity_flags};
use crate::entity::rpc_server::RpcError;
use crate::entity::{Networkable, inventory::PlayerInventory};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

fn is_vessel(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("BaseLiquidVessel"))
}

/// `MarkDirty` on vessel item `vessel`'s liquid, used up or not.
fn contents_dirty(world: &mut World, owner: Entity, vessel: u64) {
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(owner)
        && let Some((c, i)) = inv.containers.find(vessel)
    {
        let top = &mut inv.containers.0[c];
        if let Some(contents) = top.items[i].contents.as_deref_mut() {
            contents.dirty = true;
        }
        top.dirty = true;
    }
}

fn rpc_id(world: &World, name: &str) -> u32 {
    world.resource::<StringPool>().get(name)
}

/// port: BaseLiquidVessel.OnHeldChanged — a disabled (holstered) vessel stops filling; a
/// lidless one spills (`throw::on_held_changed_lidless`).
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, e: Entity) {
    if !is_vessel(world, e) {
        return;
    }
    let disabled = world.get::<Held>(e).is_some_and(|h| h.flags & entity_flags::DISABLED != 0);
    if disabled {
        fill::stop_filling(world, e);
    }
    throw::on_held_changed_lidless(world, e, disabled);
    weapon::on_held_changed(world, e);
}

/// The vessels' `DoDrink` and `SendFilling`; `false` for another target or RPC.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if !is_vessel(world, target) {
        return Ok(false);
    }
    if weapon::on_rpc(world, player, target, msg) {
        return Ok(true);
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
        if owned {
            let filling = msg.args.first().is_some_and(|b| b & 1 != 0);
            fill::set_filling(world, target, filling);
        }
        return Ok(true);
    }
    Ok(false)
}

/// port: ItemModConsumeContents.DoAction — the first item in the
/// vessel's contents whose `ItemModConsume` can act is consumed (`item_mod::consume_content`).
/// port: BaseLiquidVessel.DoDrink
#[crate::probe::hit]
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

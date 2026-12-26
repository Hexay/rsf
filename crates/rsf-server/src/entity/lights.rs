//! A player's lights: the held entity's (`Reserved5`), an emissive wearable's (`Item.Flag.IsOn`), the mounted
//! vehicle's; NPCs go through the same `LightToggle`.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use super::inventory::PlayerInventory;
use super::player_held::get_held_entity;
use super::rpc_server::RpcError;
use super::{Networkable, held_port, player_flags};
use crate::item::graph::item_flags::flag::IS_ON;
use crate::item::moves::WEAR;
use crate::loot::player_loot::{self, LootRef};
use crate::loot::{LootInventory, nested};
use crate::npc::weapon::set_lights_on;
use crate::truth::{ItemDefinitions, Prefabs};

/// port: BasePlayer.LightToggle(bool)
#[crate::probe::hit]
pub fn light_toggle(world: &mut World, player: Entity, mask: bool) {
    if let Some(held) = get_held_entity(world, player) {
        let on = mask && !held_port::lights_on(world, held);
        set_lights_on(world, held, on);
    }
    for uid in emissive_worn(world, player) {
        light_toggle_item(world, player, uid, mask);
    }
    if let Some(seat) = player_flags::get_mounted(world, player) {
        crate::vehicle::engine::light_toggle(world, seat, player);
    }
}

fn emissive_worn(world: &World, player: Entity) -> Vec<u64> {
    let Some(inv) = world.get::<PlayerInventory>(player) else { return Vec::new() };
    let defs = world.resource::<ItemDefinitions>();
    let emissive = |id: i32| defs.get(id).and_then(|d| d.wear.as_ref()).is_some_and(|w| w.emissive);
    inv.containers.0[WEAR].items.iter().filter(|i| emissive(i.itemid)).map(|i| i.uid).collect()
}

/// port: BasePlayer.LightToggle(Item, bool) — the item by uid: the player's own, else in the open loot.
#[crate::probe::hit]
fn light_toggle_item(world: &mut World, player: Entity, uid: u64, mask: bool) {
    let own = world.get_mut::<PlayerInventory>(player).is_some_and(|mut inv| {
        inv.containers.0.iter_mut().any(|c| flip(c, uid, mask))
    });
    if own || player_loot::find_item(world, player, uid).is_none() {
        return;
    }
    let sources = world.get::<crate::loot::panel::Looting>(player).map(|l| l.containers.clone()).unwrap_or_default();
    for source in sources {
        let flipped = match source {
            LootRef::Inventory(e) => world.get_mut::<LootInventory>(e).is_some_and(|mut l| flip(&mut l.0, uid, mask)),
            LootRef::Player(e, c) => world.get_mut::<PlayerInventory>(e).is_some_and(|mut i| flip(&mut i.containers.0[c], uid, mask)),
            // TODO(exact): the light of an item in a looted corpse, horse, car, shop front.
            _ => false,
        };
        if flipped {
            player_loot::mark_dirty(world, player);
            return;
        }
    }
}

fn flip(c: &mut crate::item::ItemContainer, uid: u64, mask: bool) -> bool {
    let Some(holder) = nested::holder_mut(c, uid) else { return false };
    let Some(i) = holder.find(uid) else { return false };
    let on = mask && holder.items[i].flags & IS_ON == 0;
    let item = &mut holder.items[i];
    item.flags = if on { item.flags | IS_ON } else { item.flags & !IS_ON };
    holder.dirty = true;
    true
}

/// port: BasePlayer.LightToggleItem
#[crate::probe::hit]
pub fn light_toggle_item_uid(world: &mut World, player: Entity, item_uid: u64) {
    if item_uid != 0 {
        light_toggle_item(world, player, item_uid, true);
    }
}

/// port: BasePlayer.LightToggleEntity — the held entity itself, or one of a gun's mods.
#[crate::probe::hit]
pub fn light_toggle_entity(world: &mut World, player: Entity, item_uid: u64) {
    let Some(held) = get_held_entity(world, player) else { return };
    let Some(net) = world.get::<Networkable>(held) else { return };
    if net.id.0 == item_uid {
        let on = !held_port::lights_on(world, held);
        set_lights_on(world, held, on);
    } else if world.resource::<Prefabs>().get(net.prefab_id).is_some_and(|p| p.is("BaseProjectile"))
        && let Some((on, true)) = crate::guns::attachments::toggle_mod(world, held, item_uid)
    {
        set_lights_on(world, held, on);
    }
}

/// port: BasePlayer.TurnOffAllLights
#[crate::probe::hit]
pub fn turn_off_all_lights(world: &mut World, player: Entity) {
    light_toggle(world, player, false);
    if let Some(held) = get_held_entity(world, player).filter(|&h| super::torch::is_toggleable(world, h)) {
        super::torch::set_is_on(world, held, false);
    }
}

/// port: BasePlayer.ReqLightToggle
#[crate::probe::hit]
pub fn req_light_toggle(world: &mut World, player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let item_uid = read.u64()?;
    light_toggle_item_uid(world, player, item_uid);
    Ok(())
}

/// port: BasePlayer.ReqLightToggleEntity
#[crate::probe::hit]
pub fn req_light_toggle_entity(world: &mut World, player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let item_uid = read.u64()?;
    light_toggle_entity(world, player, item_uid);
    Ok(())
}

/// port: ConVar.Inventory.lighttoggle_sv
#[crate::probe::hit]
pub fn lighttoggle_sv(world: &mut World, player: Entity) {
    if crate::combat::health_port::is_alive(world, player)
        && !player_flags::is_sleeping(world, player)
        && !super::player_stall::in_gesture(world, player)
    {
        light_toggle(world, player, true);
    }
}

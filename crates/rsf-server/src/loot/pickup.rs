//! Picking things up: `CollectibleEntity.Pickup` (hemp and other collectibles) and
//! `WorldItem.Pickup` (dropped items).

use bevy_ecs::prelude::*;
use rsf_plugins::HookItem;

use crate::combat::effects::run_at;
use crate::entity::bounds::position;
use crate::entity::rpc::{SIGNAL_GESTURE, rpc_to_group, signal_broadcast};
use crate::entity::world_item::WorldItem;
use crate::entity::{Networkable, kill};
use crate::gather::give::{GiveReason, create, give_item, give_overflowing, through_hook};
use crate::gather::pins;
use crate::rpc_surface::{Guard, guards::test};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

/// The RPC both share: `CollectibleEntity.Pickup` / `WorldItem.Pickup`.
pub const PICKUP: u32 = 2_778_075_470;

/// `CollectibleEntity.itemList = null`: already picked (a second RPC in the same frame is a no-op).
#[derive(Component, Debug)]
pub struct Collected;

/// port: BasePlayer.CanInteract() — `base::door::can_interact` without crawling.
#[crate::probe::hit]
pub fn can_interact(world: &World, player: Entity) -> bool {
    crate::base::door::can_interact(world, player, false)
}

fn is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// `CollectibleEntity.PickupEat`.
pub const PICKUP_EAT: u32 = 3_528_769_075;

/// port: CollectibleEntity.OnRpcMessage (Pickup / PickupEat) — guard MaxDistance(3), then
/// `CanInteract`. `false` when the target is no collectible.
#[crate::probe::hit]
pub fn on_collectible(world: &mut World, player: Entity, target: Entity, eat: bool) -> bool {
    if !is(world, target, "CollectibleEntity") {
        return false;
    }
    let uid = world.get::<Networkable>(target).map_or(0, |n| n.id.0);
    pins::begin_action(world, uid);
    let id = if eat { PICKUP_EAT } else { PICKUP };
    if test(world, player, target, id, Guard::distance(3.0)) && can_interact(world, player) {
        collectible_pickup(world, player, target, eat);
    } else {
        tracing::debug!(target: "rsf_server::validate", "Pickup: MaxDistance(3)/CanInteract failed");
    }
    pins::end_action(world);
    true
}

/// `Pickup` on a world entity: `false` when the target is neither type.
pub fn on_pickup(world: &mut World, player: Entity, target: Entity) -> bool {
    if on_collectible(world, player, target, false) {
        return true;
    }
    if world.get::<WorldItem>(target).is_some() {
        // port: WorldItem.OnRpcMessage (Pickup) — guard IsVisible(3).
        if test(world, player, target, PICKUP, Guard::IsVisible(3.0)) {
            world_item_pickup(world, player, target);
        } else {
            let at = |e| world.get::<crate::entity::Transform>(e).map(|t| t.position);
            tracing::debug!(target: "rsf_server::validate", "Pickup: IsVisible(3) failed (item at {:?}, player at {:?})", at(target), at(player));
        }
        return true;
    }
    false
}

crate::part_fields!(WorldItem {
    "pickupStartTime" => |w| w.2;
});

/// WorldItem.Pickup's hold time: a `canLootInWorld` item only `pickupInWorldDelay` after its
/// PickupTimer, give or take `antihack.rpc_timer_forgiveness`.
fn held_long_enough(world: &World, e: Entity) -> bool {
    let Some(WorldItem(item, _, start, _)) = world.get::<WorldItem>(e) else { return false };
    let delay = world
        .resource::<ItemDefinitions>()
        .get(item.itemid)
        .and_then(|d| d.container.as_ref())
        .map_or(0.0, |c| if c.can_loot_in_world { c.pickup_in_world_delay } else { 0.0 });
    let forgiveness = crate::conn::convars::float(world, "antihack.rpc_timer_forgiveness", 1.0);
    delay <= 0.0 || (start + delay - crate::sim::realtime(world)).abs() <= forgiveness
}

/// port: WorldItem.PickupTimer (guard IsVisible(3)) — the start of the hold.
/// TODO(exact): `CanOpenInSafeZone` here, in Pickup and RPC_OpenLoot (no item has `blockStealingInSafeZone`).
#[crate::probe::hit]
pub fn rpc_pickup_timer(world: &mut World, rpc: &crate::deployable::ctx::Rpc) -> Result<(), crate::entity::rpc_server::RpcError> {
    if can_interact(world, rpc.player) {
        let now = crate::sim::realtime(world);
        if let Some(mut w) = world.get_mut::<WorldItem>(rpc.target) {
            w.2 = now;
        }
    }
    Ok(())
}

/// port: CollectibleEntity.DoPickup — each `itemList` entry as an item (`(int)amount`; no
/// tutorial, softcore rate or double-yield modifier): when `eat`, a Food item with an
/// `ItemModConsume` is eaten, else `GiveItem` (ResourceHarvested); the pickup effect, then `Kill()`.
/// Harmony patches on it run first (`plugins::route`).
#[crate::probe::hit]
fn collectible_pickup(world: &mut World, player: Entity, e: Entity, eat: bool) {
    if !crate::plugins::route::collectible_pickup(world, e, player, eat) {
        collectible_pickup_unrouted(world, player, e, eat);
    }
}

/// [`collectible_pickup`] without Harmony routing (a patched DoPickup's original).
pub(crate) fn collectible_pickup_unrouted(world: &mut World, player: Entity, e: Entity, eat: bool) {
    if world.get::<Collected>(e).is_some() {
        return;
    }
    let Some(c) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.collectible.clone())
    else {
        return;
    };
    let defs = world.resource::<ItemDefinitions>();
    let mut items: Vec<HookItem> = c
        .items
        .iter()
        .map(|(name, amount, _tutorial)| HookItem { item_id: defs.by_name(name).map_or(0, |d| d.itemid), amount: crate::math::cast::f32_i32(*amount), skin: 0 })
        .collect();
    if crate::plugins::hooks::collectible_pickup(world, e, player, eat, &mut items) {
        return;
    }
    for HookItem { item_id, amount, .. } in items {
        let Some((id, food)) = world.resource::<ItemDefinitions>().get(item_id).map(|d| {
            let food = (d.category == "Food").then(|| d.consume.clone()).flatten();
            (d.itemid, food)
        }) else {
            continue;
        };
        let Some(item) = create(world, id, amount) else {
            continue;
        };
        match food.filter(|_| eat) {
            Some(def) => crate::item_mod::consume_loose(world, player, &item, &def),
            None => {
                let item = through_hook(world, item, |w, i| {
                    crate::plugins::hooks::collectible_pickedup(w, e, player, i);
                    false
                });
                if let Some(item) = item {
                    give_overflowing(world, player, item, GiveReason::ResourceHarvested);
                }
            }
        }
    }
    world.entity_mut(e).insert(Collected);
    let p = position(world, e).unwrap_or_default();
    if let Some(fx) = &c.pickup_effect {
        run_at(world, fx, p, rsf_physics::Vec3::UP, 0);
    }
    distribute_items(world, player, e);
    kill::kill(world, e);
}

/// port: RandomItemDispenser.DistributeItems — each chance in order (`TryAward`: won when
/// `Chance >= Random.Range(0, 1)`, or as pinned), stopping at the first win when `OnlyAwardOne`;
/// no tutorial players, so `IgnoreInTutorial` never skips.
#[crate::probe::hit]
fn distribute_items(world: &mut World, player: Entity, e: Entity) {
    let Some(r) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.components.random_items.clone())
    else {
        return;
    };
    for c in &r.chances {
        let Some(id) = world.resource::<ItemDefinitions>().by_name(&c.item).map(|d| d.itemid) else {
            continue;
        };
        let won = pins::action_win(world, id, c.amount)
            .unwrap_or_else(|| c.chance >= crate::rand::range(world, "RandomItemDispenser.DistributeItems", 0.0, 1.0));
        if !won {
            continue;
        }
        if let Some(item) = create(world, id, c.amount) {
            give_item(world, player, item, GiveReason::ResourceHarvested);
        }
        if r.only_award_one {
            break;
        }
    }
}

/// port: WorldItem.Pickup — `CanInteract` and the hold, `PickupSound` to the group, the item given
/// (PickedUp), the world entity removed (`Item.RemoveFromWorld`), the player's `pickup_item` gesture.
#[crate::probe::hit]
fn world_item_pickup(world: &mut World, player: Entity, e: Entity) {
    if !can_interact(world, player) || !held_long_enough(world, e) {
        tracing::debug!(target: "rsf_server::validate", "Pickup: CanInteract failed or pickupInWorldDelay not held");
        return;
    }
    let Some(WorldItem(item, ..)) = world.get::<WorldItem>(e).cloned() else {
        return;
    };
    let hooked = rsf_plugins::HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
    if crate::plugins::world_hooks::item_pickup(world, e, player, hooked) {
        return;
    }
    let sound = world.resource::<StringPool>().get("PickupSound");
    rpc_to_group(world, e, sound, Vec::new());
    super::pickup_wear::displace_worn_backpack(world, player, &item);
    kill::kill(world, e);
    crate::gather::give::give_world_item(world, player, item);
    signal_broadcast(world, player, SIGNAL_GESTURE, "pickup_item", 0);
}

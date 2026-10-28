//! Picking things up: `CollectibleEntity.Pickup` (hemp and other collectibles) and
//! `WorldItem.Pickup` (dropped items).

use bevy_ecs::prelude::*;

use crate::combat::effects::run_at;
use crate::entity::bounds::position;
use crate::entity::guards::{is_visible, max_distance};
use crate::entity::player::{Player, flags, life};
use crate::entity::rpc::{SIGNAL_GESTURE, rpc_to_group, signal_broadcast};
use crate::entity::world_item::WorldItem;
use crate::entity::{Networkable, kill};
use crate::gather::give::{GiveReason, create, give_item};
use crate::gather::pins;
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

/// The RPC both share: `CollectibleEntity.Pickup` / `WorldItem.Pickup`.
pub const PICKUP: u32 = 2_778_075_470;

/// `CollectibleEntity.itemList = null`: already picked (a second RPC in the same frame is a no-op).
#[derive(Component, Debug)]
pub struct Collected;

/// port: BasePlayer.CanInteract — alive, awake, not spectating (no wounds, phones, restraints).
pub fn can_interact(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| {
        p.lifestate == life::ALIVE && !p.has(flags::SLEEPING) && !p.has(flags::SPECTATING)
    })
}

fn is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// `Pickup` on a world entity: `false` when the target is neither type.
pub fn on_pickup(world: &mut World, player: Entity, target: Entity) -> bool {
    if is(world, target, "CollectibleEntity") {
        // port: CollectibleEntity.OnRpcMessage (Pickup) — guard MaxDistance(3).
        let uid = world.get::<Networkable>(target).map_or(0, |n| n.id.0);
        pins::begin_action(world, uid);
        if max_distance(world, target, player, 3.0) && can_interact(world, player) {
            collectible_pickup(world, player, target);
        } else {
            tracing::debug!(target: "rsf_server::validate", "Pickup: MaxDistance(3)/CanInteract failed");
        }
        pins::end_action(world);
        return true;
    }
    if world.get::<WorldItem>(target).is_some() {
        // port: WorldItem.OnRpcMessage (Pickup) — guard IsVisible(3).
        if is_visible(world, target, player, 3.0) && can_interact(world, player) {
            world_item_pickup(world, player, target);
        } else {
            let at = |e| world.get::<crate::entity::Transform>(e).map(|t| t.position);
            tracing::debug!(target: "rsf_server::validate", "Pickup: IsVisible(3)/CanInteract failed (item at {:?}, player at {:?})", at(target), at(player));
        }
        return true;
    }
    false
}

/// port: CollectibleEntity.DoPickup (not eating) — each `itemList` entry as an item
/// (`(int)amount`; no tutorial, softcore rate or double-yield modifier), `GiveItem`
/// (ResourceHarvested), the pickup effect, then `Kill()`.
fn collectible_pickup(world: &mut World, player: Entity, e: Entity) {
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
    for (name, amount, _tutorial) in &c.items {
        let Some(id) = world
            .resource::<ItemDefinitions>()
            .by_name(name)
            .map(|d| d.itemid)
        else {
            continue;
        };
        if let Some(item) = create(world, id, *amount as i32) {
            give_item(world, player, item, GiveReason::ResourceHarvested);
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

/// port: WorldItem.Pickup — `PickupSound` to the group, the item given (PickedUp), the world
/// entity removed (`Item.RemoveFromWorld`), the player's `pickup_item` gesture.
fn world_item_pickup(world: &mut World, player: Entity, e: Entity) {
    let Some(WorldItem(item)) = world.get::<WorldItem>(e).cloned() else {
        return;
    };
    let sound = world.resource::<StringPool>().get("PickupSound");
    rpc_to_group(world, e, sound, Vec::new());
    kill::kill(world, e);
    give_item(world, player, item, GiveReason::PickedUp);
    signal_broadcast(world, player, SIGNAL_GESTURE, "pickup_item", 0);
}

//! Picking things up: `CollectibleEntity.Pickup` (hemp and other collectibles) and
//! `WorldItem.Pickup` (dropped items).

use bevy_ecs::prelude::*;

use crate::combat::effects::run_at;
use crate::entity::bounds::position;
use crate::entity::guards::{is_visible, max_distance};
use crate::entity::player::{Player, flags, life};
use crate::entity::rpc::rpc_to_group;
use crate::entity::world_item::WorldItem;
use crate::entity::{Networkable, kill};
use crate::gather::give::{GiveReason, create, give_item};
use crate::net::{Outbox, Priority, SendInfo, SendMethod};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

/// The RPC both share: `CollectibleEntity.Pickup` / `WorldItem.Pickup`.
pub const PICKUP: u32 = 2_778_075_470;
/// `BaseEntity.Signal.Gesture`.
const GESTURE: i32 = 12;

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
        if max_distance(world, target, player, 3.0) && can_interact(world, player) {
            collectible_pickup(world, player, target);
        }
        return true;
    }
    if world.get::<WorldItem>(target).is_some() {
        // port: WorldItem.OnRpcMessage (Pickup) — guard IsVisible(3).
        if is_visible(world, target, player, 3.0) && can_interact(world, player) {
            world_item_pickup(world, player, target);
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
    if let Some(fx) = &c.pickup_effect {
        let p = position(world, e).unwrap_or_default();
        run_at(world, fx, p, rsf_physics::Vec3::UP, 0);
    }
    kill::kill(world, e);
}

/// port: WorldItem.Pickup — `PickupSound` to the group, the item given (PickedUp), the world
/// entity removed (`Item.RemoveFromWorld`), the player's `pickup_item` gesture.
fn world_item_pickup(world: &mut World, player: Entity, e: Entity) {
    let Some(WorldItem(item)) = world.get::<WorldItem>(e).cloned() else {
        return;
    };
    let pool = world.resource::<StringPool>();
    let (sound, signal) = (pool.get("PickupSound"), pool.get("SignalFromServerEx"));
    rpc_to_group(world, e, sound, Vec::new());
    kill::kill(world, e);
    give_item(world, player, item, GiveReason::PickedUp);
    signal_broadcast(world, player, signal, GESTURE, "pickup_item");
}

/// port: BaseEntity.SignalBroadcast(Signal,string,Connection) — `SignalFromServerEx(int, string,
/// ulong source 0)` to the group, unreliable and immediate.
fn signal_broadcast(world: &mut World, e: Entity, name: u32, signal: i32, arg: &str) {
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    let Some(g) = net.group else { return };
    let mut args = signal.to_le_bytes().to_vec();
    args.extend((arg.len() as u32).to_le_bytes());
    args.extend(arg.as_bytes());
    args.extend(0u64.to_le_bytes());
    let msg = rsf_net::RpcMessage {
        entity: net.id.0,
        name_id: name,
        args,
    };
    let subs = world
        .resource::<crate::entity::groups::Groups>()
        .subscribers(g)
        .to_vec();
    let info = SendInfo {
        method: SendMethod::Unreliable,
        priority: Priority::Immediate,
        channel: 0,
    };
    if let Some(data) = crate::net::encode(&msg) {
        world.resource_mut::<Outbox>().broadcast(subs, &data, info);
    }
}

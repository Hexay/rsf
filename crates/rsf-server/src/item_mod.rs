//! `Item.ServerCommand` → `ItemMod.ServerCommand`: the menu option (`ItemModMenuOption`) that
//! runs an item's consume action (`ItemModConsume`). Held entities' `ServerCommand` and the other
//! item mods' commands are not ported.

use bevy_ecs::prelude::*;

use crate::building::pay::use_items;
use crate::combat::effects::run_on;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, model_flags};
use crate::entity::rpc::{SIGNAL_GESTURE, signal_broadcast};
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::Item;
use crate::math::curve;
use crate::sim::SimTime;
use crate::truth::ItemDefinitions;
use crate::truth::consume::ConsumeDef;

/// `PlayerMetabolism.lastConsumeTime`, sim seconds (no component: −∞).
#[derive(Component, Debug, Clone, Copy)]
pub struct LastConsume(pub f32);

fn item_of(world: &World, player: Entity, uid: u64) -> Option<Item> {
    world.get::<PlayerInventory>(player)?.containers.item(uid).cloned()
}

/// port: Item.ServerCommand — the item mods' half: `ItemModMenuOption.ServerCommand` (the
/// option's `commandName`, then its target's `CanDoAction` / `DoAction`).
pub fn server_command(world: &mut World, player: Entity, uid: u64, command: &str) {
    let pinned = if command == "consume" { crate::gather::pins::take_consume(world) } else { None };
    let Some(itemid) = item_of(world, player, uid).map(|i| i.itemid) else {
        return;
    };
    let Some(def) = world
        .resource::<ItemDefinitions>()
        .get(itemid)
        .and_then(|d| d.consume.clone())
    else {
        return;
    };
    if command == def.command && can_consume(world, player) {
        do_action(world, player, uid, &def, pinned.as_deref());
    }
}

/// port: ItemModConsume.CanDoAction — never mounted, so only `PlayerMetabolism.CanConsume`:
/// more than a second since the last (no water: the head is never underwater).
fn can_consume(world: &World, player: Entity) -> bool {
    let now = world.resource::<SimTime>().seconds();
    world
        .get::<LastConsume>(player)
        .is_none_or(|l| now - l.0 > 1.0)
}

/// port: ItemModConsume.DoAction — the consume effect over the player's head, the consumable's
/// effects (`metabolism::consume`), the products, then the item used (or its condition lost).
/// No missions or modifiers. `pinned`: a replay's products for this action (`gather::pins`),
/// which replace the `Random.Range` rolls.
fn do_action(world: &mut World, player: Entity, uid: u64, def: &ConsumeDef, pinned: Option<&[(i32, i32)]>) {
    let Some(Item { amount, condition, .. }) = item_of(world, player, uid) else {
        return;
    };
    if amount < 1 {
        return;
    }
    if let Some(fx) = &def.consume_effect {
        let ducked = world
            .get::<Player>(player)
            .is_some_and(|p| p.model_state.flags & model_flags::DUCKED != 0);
        let y = if ducked { 1.0 } else { 2.0 };
        let zero = rsf_physics::Vec3::ZERO;
        run_on(world, fx, player, 0, rsf_physics::v3(0.0, y, 0.0), zero, 0, 0);
    }
    let now = world.resource::<SimTime>().seconds();
    world.entity_mut(player).insert(LastConsume(now));
    let per = def.amount_to_consume.max(1) as f32;
    let used = (amount as f32).min(per);
    let fraction = if def.condition_fraction_to_lose > 0.0 {
        def.condition_fraction_to_lose
    } else {
        condition.map_or(1.0, |(c, max)| c / max)
    };
    let scale = used / per * fraction;
    crate::metabolism::consume::apply_consumable(world, player, &def.effects, scale);
    for p in &def.product {
        let id = world.resource::<ItemDefinitions>().by_name(&p.item).map(|d| d.itemid);
        let n = match pinned {
            Some(g) => g.iter().find(|&&(i, _)| Some(i) == id).map_or(0, |&(_, n)| n),
            None => {
                let roll = crate::rand::range(world, "ItemModConsume.DoAction", 0.0, 1.0);
                let random = curve::evaluate(&p.curve, roll).round_ties_even();
                (random * fraction).round_ties_even() as i32
            }
        };
        if let Some(item) = id.filter(|_| n > 0).and_then(|id| create(world, id, n)) {
            give_item(world, player, item, GiveReason::Generic);
        }
    }
    // Vanilla broadcasts the gesture only when `eatGesture` is empty (an inverted test).
    if def.eat_gesture.is_empty() {
        signal_broadcast(world, player, SIGNAL_GESTURE, "", 0);
    }
    if def.condition_fraction_to_lose > 0.0 {
        lose_condition(world, player, uid, def.condition_fraction_to_lose);
    } else {
        use_items(world, player, uid, used as i32);
    }
}

/// `item.LoseCondition(fraction × maxCondition)`.
fn lose_condition(world: &mut World, player: Entity, uid: u64, fraction: f32) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some((c, i)) = inv.containers.find(uid) else {
        return;
    };
    let max = inv.containers.0[c].items[i].condition.map_or(0.0, |(_, m)| m);
    if inv.containers.0[c].items[i].lose_condition(fraction * max).0 {
        inv.containers.0[c].dirty = true;
    }
}

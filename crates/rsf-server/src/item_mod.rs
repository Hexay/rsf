//! `Item.ServerCommand` → `ItemMod.ServerCommand`: the menu option (`ItemModMenuOption`) that
//! runs an item's consume action (`ItemModConsume`). The other item mods' commands: `item_menu`.

use bevy_ecs::prelude::*;

use crate::combat::effects::run_on;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, model_flags};
use crate::entity::rpc::{SIGNAL_GESTURE, signal_broadcast};
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::Item;
use crate::loot::reach::{self, Root};
use crate::math::curve;
use crate::sim::SimTime;
use crate::truth::ItemDefinitions;
use crate::truth::consume::ConsumeDef;

/// `PlayerMetabolism.lastConsumeTime`, sim seconds (no component: −∞).
#[derive(Component, Debug, Clone, Copy)]
pub struct LastConsume(pub f32);

fn item_of(world: &World, player: Entity, uid: u64) -> Option<Item> {
    reach::item(world, player, uid)
}

/// port: Item.ServerCommand — the item mods' half: `ItemModMenuOption.ServerCommand` (the
/// option's `commandName`, then its target's `CanDoAction` / `DoAction`).
#[crate::probe::hit]
pub fn server_command(world: &mut World, player: Entity, uid: u64, command: &str) {
    if command == crate::blueprints::study::COMMAND {
        return crate::blueprints::study::server_command(world, player, uid);
    }
    let pinned = if command == "consume" { crate::gather::pins::take_consume(world) } else { None };
    let Some(itemid) = item_of(world, player, uid).map(|i| i.itemid) else {
        return;
    };
    let def = world.resource::<ItemDefinitions>().get(itemid);
    if command == "consumecontents" && def.is_some_and(|d| d.consume_contents) {
        return crate::liquid::drink(world, player, uid);
    }
    let Some(def) = def.and_then(|d| d.consume.clone()) else {
        return;
    };
    if !def.command.is_empty() && command == def.command && can_consume(world, player) {
        let item = Target { parent: None, uid };
        do_action(world, player, item, &def, pinned.as_deref());
    }
}

/// port: ItemModConsume.DoAction on `player`'s item `uid`, unchecked (`Food.Consume`).
#[crate::probe::hit]
pub fn do_consume(world: &mut World, player: Entity, uid: u64) {
    let Some(itemid) = item_of(world, player, uid).map(|i| i.itemid) else {
        return;
    };
    if let Some(def) = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.consume.clone()) {
        do_action(world, player, Target { parent: None, uid }, &def, None);
    }
}

/// `item` of an `ItemModConsume`'s action, in `parent`'s contents when set.
#[derive(Clone, Copy)]
struct Target {
    parent: Option<u64>,
    uid: u64,
}

/// port: ItemModConsume.DoAction on an item in a vessel's contents (`liquid::drink`).
#[crate::probe::hit]
pub fn consume_content(world: &mut World, player: Entity, parent: u64, uid: u64, def: &ConsumeDef) {
    do_action(world, player, Target { parent: Some(parent), uid }, def, None);
}

fn target_item(world: &World, player: Entity, t: Target) -> Option<Item> {
    let Some(parent) = t.parent else {
        return item_of(world, player, t.uid);
    };
    let c = item_of(world, player, parent)?.contents?;
    c.items.iter().find(|i| i.uid == t.uid).cloned()
}

/// port: Item.UseItem on a content item — the stack shrinks, an empty one is removed; the parent
/// item's container is dirtied (`ItemContainer.MarkDirty` → `parent.MarkDirty`).
#[crate::probe::hit]
pub(crate) fn use_content(world: &mut World, player: Entity, parent: u64, uid: u64, n: i32) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some((c, i)) = inv.containers.find(parent) else {
        return;
    };
    let top = &mut inv.containers.0[c];
    let Some(contents) = top.items[i].contents.as_deref_mut() else {
        return;
    };
    let Some(k) = contents.find(uid) else { return };
    if crate::item::take::use_item(&mut contents.items[k], n) {
        crate::item::removes::remove_player_item(world, player, uid);
    } else if n > 0 {
        contents.dirty = true;
        top.dirty = true;
    }
}

/// port: ItemModConsume.CanDoAction — never mounted, so only `PlayerMetabolism.CanConsume`:
/// more than a second since the last (no water: the head is never underwater).
#[crate::probe::hit]
pub fn can_consume(world: &World, player: Entity) -> bool {
    let now = world.resource::<SimTime>().seconds();
    world
        .get::<LastConsume>(player)
        .is_none_or(|l| now - l.0 > 1.0)
}

/// port: ItemModConsume.DoAction — the consume effect over the player's head, the consumable's
/// effects (`metabolism::consume`) and modifiers, the products, then the item used (or its
/// condition lost). No missions. `pinned`: a replay's products for this action (`gather::pins`),
/// which replace the `Random.Range` rolls.
#[crate::probe::hit]
fn do_action(world: &mut World, player: Entity, t: Target, def: &ConsumeDef, pinned: Option<&[(i32, i32)]>) {
    let Some(item) = target_item(world, player, t) else {
        return;
    };
    let Some(used) = consume_effects(world, player, &item, def, pinned) else {
        return;
    };
    match t.parent {
        Some(_) if reach::find(world, player, t.uid).is_some_and(|f| matches!(f.parent.root, Root::Loot(_))) => {
            reach::use_items(world, player, t.uid, crate::math::cast::f32_i32(used));
        }
        Some(parent) => use_content(world, player, parent, t.uid, crate::math::cast::f32_i32(used)),
        None if def.condition_fraction_to_lose > 0.0 => {
            lose_condition(world, player, t.uid, def.condition_fraction_to_lose);
        }
        None => reach::use_items(world, player, t.uid, crate::math::cast::f32_i32(used)),
    }
}

/// port: ItemModConsume.DoAction on an item in no container (`CollectibleEntity.DoPickup`
/// eating): nothing is left to use up.
#[crate::probe::hit]
pub fn consume_loose(world: &mut World, player: Entity, item: &Item, def: &ConsumeDef) {
    consume_effects(world, player, item, def, None);
}

/// port: ItemModConsume.DoAction on an item of an entity's container (`LiquidContainer.SVDrink`):
/// the amount the caller uses up, `None` when nothing was eaten.
#[crate::probe::hit]
pub fn consume_from(world: &mut World, player: Entity, item: &Item, def: &ConsumeDef) -> Option<f32> {
    consume_effects(world, player, item, def, None)
}

/// `DoAction` up to using the item up; `None` when it had nothing to eat, else the amount used.
fn consume_effects(world: &mut World, player: Entity, item: &Item, def: &ConsumeDef, pinned: Option<&[(i32, i32)]>) -> Option<f32> {
    let Item { amount, condition, .. } = *item;
    if amount < 1 {
        return None;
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
    crate::modifiers::add_to_player(world, player, &def.modifiers);
    for p in &def.product {
        let id = world.resource::<ItemDefinitions>().by_name(&p.item).map(|d| d.itemid);
        let n = match pinned {
            Some(g) => g.iter().find(|&&(i, _)| Some(i) == id).map_or(0, |&(_, n)| n),
            None => {
                let roll = crate::rand::range(world, "ItemModConsume.DoAction", 0.0, 1.0);
                let random = curve::evaluate(&p.curve, roll).round_ties_even();
                crate::math::mathf::round_to_int(random * fraction)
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
    Some(used)
}

/// `item.LoseCondition(fraction × maxCondition)`. TODO(exact): in a worn backpack or the open loot one that
/// breaks runs no `OnBroken`.
fn lose_condition(world: &mut World, player: Entity, uid: u64, fraction: f32) {
    let Some(found) = reach::find(world, player, uid) else { return };
    let lost = fraction * found.item.condition.map_or(0.0, |(_, max)| max);
    if matches!(found.parent.root, Root::Own(_)) && found.parent.uid == found.root_uid {
        crate::entity::held::item_lose_condition(world, player, uid, lost);
    } else {
        reach::edit(world, player, uid, |i| i.condition = i.condition.map(|(c, max)| ((c - lost).max(0.0), max)));
    }
}

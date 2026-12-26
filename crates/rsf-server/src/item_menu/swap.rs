//! `ItemModSwap`: gutted fish, crushed skulls, extracted honeycombs.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::{Cmd, Fields, int, item_ref, single, text};
use crate::building::pay::use_items;
use crate::entity::rpc::command;
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::Item;
use crate::item_create::set_ownership_by;
use crate::modifiers::{PlayerModifiers, Type};
use crate::rand;
use crate::truth::ItemDefinitions;

/// `ItemOwnershipPhrases.GenericPhrase`.
const GENERIC: &str = "ownership.generic";

/// One `ItemAmount` of the mod.
struct Amount {
    itemid: i32,
    amount: f32,
}

/// port: ItemModMenuOption.ServerCommand — an `ItemModSwap` target; consuming is `item_mod`'s, studying
/// `blueprints::study`'s. No item with a swap has an `ItemMod` condition, so `CanDoAction` holds.
#[crate::probe::hit]
pub(super) fn menu_option(world: &mut World, cmd: Cmd, option: &Fields, mods: &[(String, Fields)]) {
    let target = text(option, "actionTarget").split(':').next().unwrap_or_default();
    if !matches!(target, "ItemModSwap" | "NucleusGradeItemSwap") {
        return;
    }
    if let Some((_, fields)) = mods.iter().find(|(kind, _)| kind == target) {
        do_action(world, cmd, fields);
    }
}

/// port: ItemModSwap.DoAction — every `becomeItem`, one of `RandomOptions`, then the item used.
/// TODO(exact): an era other than None filters both lists.
#[crate::probe::hit]
pub(super) fn do_action(world: &mut World, cmd: Cmd, fields: &Fields) {
    let Some(item) = cmd.item(world) else { return };
    let options = amounts(world, fields, "RandomOptions");
    let weights: Vec<f32> = list(fields, "RandomWeights").iter().map(single).collect();
    if item.amount < 1 && weights.is_empty() && options.is_empty() {
        return;
    }
    for a in &amounts(world, fields, "becomeItem") {
        spawn_item(world, cmd, fields, a, true);
    }
    if !options.is_empty() {
        let at = if weights.len() == options.len() { pick_weighted(world, &weights) } else { pick(world, options.len()) };
        spawn_item(world, cmd, fields, &options[at], false);
    }
    if flag(fields, "sendPlayerDropNotification") {
        note(world, cmd.player, item.itemid, -1);
    }
    if let Some(at) = crate::entity::bounds::position(world, cmd.player) {
        crate::combat::effects::run_at(world, text(fields, "actionEffect"), at, rsf_physics::v3(0.0, 1.0, 0.0), 0);
    }
    use_items(world, cmd.player, cmd.uid, 1);
}

/// port: ItemModSwap.PickRandomChoice
#[crate::probe::hit]
fn pick(world: &mut World, n: usize) -> usize {
    let n = i32::try_from(n).unwrap_or(i32::MAX);
    usize::try_from(rand::range_int(world, "ItemModSwap.PickRandomChoice", 0, n)).unwrap_or_default()
}

/// port: ItemModSwap.PickWeightedRandomChoice
#[crate::probe::hit]
fn pick_weighted(world: &mut World, weights: &[f32]) -> usize {
    let total: f32 = weights.iter().fold(0.0, |sum, w| sum + w);
    let roll = rand::range(world, "ItemModSwap.PickWeightedRandomChoice", 0.0, total);
    let mut sum = 0.0;
    let hit = weights.iter().position(|w| {
        sum += w;
        roll <= sum
    });
    hit.unwrap_or(weights.len() - 1)
}

/// port: ItemModSwap.SpawnItem — over a full stack at most five stacks are split off first.
#[crate::probe::hit]
fn spawn_item(world: &mut World, cmd: Cmd, fields: &Fields, a: &Amount, tea: bool) {
    let mut scale = 1.0;
    if tea && a.amount > 1.0 && flag(fields, "ApplyHarvestingTea") {
        scale += world.get::<PlayerModifiers>(cmd.player).map_or(0.0, |m| m.get_value(Type::HARVESTING, 0.0));
    }
    let Some(mut item) = create(world, a.itemid, crate::math::cast::f32_i32(a.amount * scale)) else { return };
    let source = cmd.item(world).map(|i| i.itemid);
    let defs = world.resource::<ItemDefinitions>();
    let token = source.and_then(|id| defs.item_loot.get(&defs.get(id)?.shortname)).map(|l| l.swap_token.clone());
    set_ownership_by(world, &mut item, cmd.player, token.as_deref().filter(|t| !t.is_empty()).unwrap_or(GENERIC));
    if item_ref(world, text(fields, "NucleusItem")) == Some(item.itemid) {
        item.instance_data = Some(Box::default());
    }
    for _ in 0..5 {
        if item.amount <= item.stackable {
            break;
        }
        let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        let n = item.stackable;
        let part = crate::item::give::split_item(world.resource::<ItemDefinitions>(), &mut item, n, uid, None);
        if let Some(part) = part {
            give_out(world, cmd, fields, part);
        }
    }
    give_out(world, cmd, fields, item);
}

/// port: ItemModSwap.GiveOutItem — into the swapped item's container, else `GiveItem`.
#[crate::probe::hit]
fn give_out(world: &mut World, cmd: Cmd, fields: &Fields, item: Item) {
    if flag(fields, "sendPlayerPickupNotification") {
        note(world, cmd.player, item.itemid, item.amount);
    }
    let Some(to) = cmd.container(world) else { return };
    if let Err(item) = cmd.move_into(world, item, to, -1) {
        give_item(world, cmd.player, item, GiveReason::Generic);
    }
}

fn note(world: &mut World, player: Entity, itemid: i32, amount: i32) {
    command(world, player, "note.inv", &[itemid.to_string(), amount.to_string()]);
}

fn flag(f: &Fields, key: &str) -> bool {
    int(f, key) != 0 || f.get(key).and_then(Value::as_bool).unwrap_or_default()
}

fn list<'a>(f: &'a Fields, key: &str) -> &'a [Value] {
    f.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn amounts(world: &World, f: &Fields, key: &str) -> Vec<Amount> {
    let one = |v: &Value| {
        let itemid = item_ref(world, v.get("itemDef")?.as_str()?)?;
        Some(Amount { itemid, amount: v.get("amount").map_or(0.0, single) })
    };
    list(f, key).iter().filter_map(one).collect()
}

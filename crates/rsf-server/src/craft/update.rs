//! The timed half of `ItemCrafter`: `ServerUpdate` (run from `PlayerInventory.ServerUpdate`'s
//! 0.1 s invoke) starts the queue's first task, then finishes it once its time is up.

use bevy_ecs::prelude::*;

use super::crafter::{CraftTask, ItemCrafter};
use super::workbench;
use crate::config::ServerConfig;
use crate::deployable::farm::workbench_upgrades;
use crate::entity::bounds::eyes_position;
use crate::entity::inventory::create_item;
use crate::entity::player::{Player, flags};
use crate::entity::rpc::command;
use crate::entity::world_item;
use crate::item::take::use_item;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::{Blueprint, Blueprints};

/// `ItemOwnershipPhrases.CraftedPhrase.token`.
pub const OWNERSHIP_CRAFTED: &str = "ownership.crafted";

/// port: ItemCrafter.GetScaledDuration — one level above the blueprint's halves the time, two
/// or more quarter it. No tutorial islands.
#[crate::probe::hit]
pub fn scaled_duration(bp: &Blueprint, target_time: f32, workbench_level: f32) -> f32 {
    let over = workbench_level - bp.workbench_level() as f32;
    if over == 1.0 {
        target_time * 0.5
    } else if over >= 2.0 {
        target_time * 0.25
    } else {
        target_time
    }
}

/// The blueprint's craft time GetScaledDuration scales.
pub fn blueprint_time(world: &World, bp: &Blueprint) -> f32 {
    world.resource::<ItemDefinitions>().get(bp.itemid).map_or(bp.time, |d| bp.craft_time(d))
}

/// `object.ToString()` of a float as `ConsoleSystem.BuildCommand` writes it.
pub fn float_arg(v: f32) -> String {
    rsf_vectors::cs_format::single(v)
}

/// port: ItemCrafter.ServerUpdate — a cancelled head is dropped with `note.craft_done uid 0`;
/// an unstarted one starts (`note.craft_start uid duration amount`; an admin with
/// `craft.instant` gets 1 s); a due one crafts one item and restarts or leaves. A crafted one
/// ends with `owner.InvalidateNetworkCache()`.
#[crate::probe::hit]
pub fn server_update(world: &mut World, player: Entity) {
    let Some(head) = world
        .get::<ItemCrafter>(player)
        .and_then(|c| c.queue.front().cloned())
    else {
        return;
    };
    if head.cancelled {
        command(
            world,
            player,
            "note.craft_done",
            &[head.task_uid.to_string(), "0".into()],
        );
        with_crafter(world, player, |c| {
            c.queue.pop_front();
        });
        return;
    }
    let level = workbench::current_craft_level(world, player);
    let now = crate::sim::realtime(world);
    if head.end_time > now {
        return;
    }
    let Some(bp) = world.resource::<Blueprints>().get(head.itemid).cloned() else {
        return;
    };
    if head.end_time == 0.0 {
        let bench = workbench::cached_bench(world, player);
        let time = blueprint_time(world, &bp);
        let mut duration = crate::plugins::route::scaled_duration(world, bp.itemid, level).unwrap_or_else(|| scaled_duration(&bp, time, level));
        if let Some(b) = bench {
            duration *= workbench_upgrades::craft_speed_multiplier(world, b, head.amount, head.num_crafted);
        }
        let instant = world.resource::<ServerConfig>().craft_instant
            && world
                .get::<Player>(player)
                .is_some_and(|p| p.has(flags::IS_ADMIN));
        let end = if instant { now + 1.0 } else { now + duration };
        with_crafter(world, player, |c| {
            if let Some(t) = c.queue.front_mut() {
                t.workbench = bench;
                t.end_time = end;
            }
        });
        let args = [
            head.task_uid.to_string(),
            float_arg(duration),
            head.amount.to_string(),
        ];
        command(world, player, "note.craft_start", &args);
        return;
    }
    let mut task = head;
    finish_crafting(world, player, &bp, &mut task);
    with_crafter(world, player, |c| {
        if task.amount <= 0 {
            c.queue.pop_front();
        } else if let Some(t) = c.queue.front_mut() {
            *t = CraftTask {
                end_time: 0.0,
                ..task
            };
        }
    });
    crate::entity::net_cache::invalidate(world, player);
}

fn with_crafter(world: &mut World, player: Entity, f: impl FnOnce(&mut ItemCrafter)) {
    if let Some(mut c) = world.get_mut::<ItemCrafter>(player) {
        f(&mut c);
    }
}

/// port: ItemCrafter.FinishCrafting — one item of `amountToCreate` (with its held entity),
/// `ownership.crafted`, the ingredients for one craft used from the taken items (vanilla's
/// `UseItem(num)` with the full remainder, kept), `note.craft_done uid 1 remaining`, then
/// `GiveItem` with `note.inv itemid amount`, or dropped with `+amount`/`-amount` toasts. The bench's
/// bonus items come before the ingredients go. No skins, achievements or missions.
#[crate::probe::hit]
fn finish_crafting(world: &mut World, player: Entity, bp: &Blueprint, task: &mut CraftTask) {
    task.amount -= 1;
    task.num_crafted += 1;
    let defs = world.resource::<ItemDefinitions>();
    let Some(short) = defs.get(bp.itemid).map(|d| d.shortname.clone()) else {
        return;
    };
    let Some(mut item) = create_item(world, &short) else {
        return;
    };
    item.amount = bp.amount_to_create;
    if task.instance_data.is_some() {
        item.instance_data.clone_from(&task.instance_data);
    }
    let amount = item.amount;
    if let Some((c, m)) = item.condition.as_mut()
        && task.condition_scale != 1.0
    {
        *m *= task.condition_scale;
        *c = *m;
    }
    crate::item_create::virgin_spawn(world, &mut item, true);
    crate::item_create::set_ownership_by(world, &mut item, player, OWNERSHIP_CRAFTED);
    if let Some(bench) = task.workbench.filter(|&b| world.get_entity(b).is_ok()) {
        crate::deployable::farm::workbench_bonus::apply_upgrades(world, bench, &mut item);
        crate::deployable::farm::workbench_bonus::give_bonus_items(world, bench, player, bp, task.amount + task.num_crafted, &item);
    }
    for (ingredient, n) in bp.ingredients() {
        let mut need = n;
        for taken in task.taken.iter_mut() {
            if taken.itemid == ingredient {
                let used = taken.amount.min(need);
                let n = crate::plugins::item_hooks::item_use_loose(world, player, taken, need);
                use_item(taken, n);
                need -= used;
            }
            if need <= 0 {
                break;
            }
        }
    }
    let (used_up, left): (Vec<_>, Vec<_>) = std::mem::take(&mut task.taken).into_iter().partition(|i| i.amount == 0);
    task.taken = left;
    for i in &used_up {
        crate::building::pay::remove_item(world, i);
    }
    let args = [task.task_uid, 1, task.amount].map(|v| v.to_string());
    command(world, player, "note.craft_done", &args);
    let t = crate::plugins::player_hooks::Task { itemid: bp.itemid, uid: task.task_uid, amount: task.amount, skin: task.skin_id };
    let mut hi = rsf_plugins::HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
    crate::plugins::player_hooks::item_craft_finished(world, player, &t, item.uid, &mut hi);
    (item.amount, item.skin) = (hi.amount, hi.skin);
    give(world, player, item, amount);
}

/// port: PlayerInventory.GiveItem(Item,ItemContainer,GiveItemOptions) from FinishCrafting, with its toasts.
#[crate::probe::hit]
fn give(world: &mut World, player: Entity, item: crate::item::Item, amount: i32) {
    let itemid = item.itemid;
    let rest = crate::gather::give::place(world, player, item, |c, defs, item| c.give(defs, item, None)).err();
    let toast = |n: i32| [itemid.to_string(), n.to_string()];
    command(world, player, "note.inv", &toast(amount));
    match rest {
        None => {}
        Some(item) => {
            command(world, player, "note.inv", &toast(-item.amount));
            drop_item(world, player, item);
        }
    }
}

/// `item.Drop(container.dropPosition, container.dropVelocity)` of a player's container.
pub(crate) fn drop_item(world: &mut World, player: Entity, item: crate::item::Item) {
    let at = eyes_position(world, player).into();
    let v = crate::item_physics::velocity::player_drop(world, player);
    world_item::drop_moving(world, item, at, v);
}

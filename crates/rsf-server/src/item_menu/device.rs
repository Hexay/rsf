//! Commands of items that are devices: reload, refill, frequencies, pager and phone switches.

use bevy_ecs::prelude::*;

use super::{Cmd, Fields, int, single};
use crate::base::flags::{BROKEN, ON, RESERVED1, RESERVED2};
use crate::deployable::ctx;
use crate::deployable::electric::{rf, rf_menu};
use crate::entity::associated::entity_of;
use crate::entity::{NetId, NetIndex};
use crate::guns::magazine::Magazine;
use crate::item::item_flags::IS_ON;
use crate::truth::ItemDefinitions;

/// `player.IsSwimming() || !HasCraftLevel(player)`.
fn refused(world: &mut World, cmd: Cmd, fields: &Fields) -> bool {
    crate::entity::standing::is_swimming(world, cmd.player)
        || crate::craft::workbench::current_craft_level(world, cmd.player) < int(fields, "workbenchLvlRequired") as f32
}

fn held(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|_| id != 0)
}

/// port: ItemModReload.ServerCommand
#[crate::probe::hit]
pub(super) fn reload(world: &mut World, cmd: Cmd, fields: &Fields) {
    if refused(world, cmd, fields) {
        return;
    }
    let Some(weapon) = cmd.item(world).and_then(|i| held(world, i.held_entity)) else { return };
    let Some(missing) = world.get::<Magazine>(weapon).map(|m| m.capacity - m.contents) else { return };
    if missing != 0 && crate::guns::load::try_reload_magazine(world, cmd.player, weapon, missing) {
        cmd.success(world, fields);
        cmd.edit(world, |_| {});
    }
}

/// port: ItemModRepair.ServerCommand — `Item.DoRepair` for free.
#[crate::probe::hit]
pub(super) fn refill(world: &mut World, cmd: Cmd, fields: &Fields) {
    if refused(world, cmd, fields) {
        return;
    }
    if cmd.item(world).and_then(|i| i.condition).is_none_or(|(c, max)| c / max >= 1.0) {
        return;
    }
    do_repair(world, cmd, fields.get("conditionLost").map_or(0.0, single));
    cmd.success(world, fields);
}

/// port: Item.DoRepair — on an item the player carries (the bench's: `farm::repair_bench`).
#[crate::probe::hit]
pub(super) fn do_repair(world: &mut World, cmd: Cmd, max_loss_fraction: f32) {
    let Some(item) = cmd.item(world) else { return };
    let Some(def) = world.resource::<ItemDefinitions>().get(item.itemid) else { return };
    let Some(condition) = item.condition.map(|c| crate::deployable::farm::repair_bench::repaired(c, def, max_loss_fraction)) else { return };
    cmd.edit(world, |i| i.condition = Some(condition));
    if let Some(e) = held(world, item.held_entity) {
        ctx::set(world, e, BROKEN, false);
    }
}

/// port: ItemModSetFrequency.ServerCommand — "SetFrequency:<n>", "rf_on", "rf_off".
#[crate::probe::hit]
pub(super) fn set_frequency(world: &mut World, cmd: Cmd, fields: &Fields, command: &str) {
    let flag = |name: &str| fields.get(name).and_then(serde_json::Value::as_bool).unwrap_or_default();
    let only = flag("onlyFrequency");
    if command.contains("SetFrequency") {
        let Some(item) = cmd.item(world) else { return };
        let detonator = held(world, item.held_entity).filter(|&e| ctx::is(world, e, "Detonator"));
        if only && detonator.is_some_and(|e| rf_menu::on_cooldown(world, e)) {
            return;
        }
        let number = command.split_once(':').map_or(command, |(_, n)| n);
        let Ok(freq) = number.trim().parse::<i32>() else { return };
        if let Some(e) = detonator {
            rf::detonator_change(world, cmd.player, e, freq);
            if only {
                rf_menu::start_cooldown(world, e);
            }
        } else {
            cmd.edit(world, |i| i.instance_data.get_or_insert_default().data_int = freq);
            if flag("loseConditionOnChange") {
                let max = item.condition.map_or(0.0, |(_, max)| max);
                crate::entity::held::item_lose_condition(world, cmd.player, cmd.uid, max * 0.01);
            }
        }
    }
    match command {
        "rf_on" if !only => cmd.edit(world, |i| i.flags |= IS_ON),
        "rf_off" if !only => {
            let default = int(fields, "defaultFrequency");
            cmd.edit(world, |i| {
                i.instance_data.get_or_insert_default().data_int = default;
                i.flags &= !IS_ON;
            });
        }
        _ => {}
    }
}

/// port: ItemModPager.ServerCommand
#[crate::probe::hit]
pub(super) fn pager(world: &mut World, cmd: Cmd, command: &str) {
    let Some(e) = cmd.item(world).and_then(|i| entity_of(world, &i)) else { return };
    match command {
        "stop" => pager_set_off(world, e),
        "silenton" => pager_set_silent_mode(world, e, true),
        "silentoff" => pager_set_silent_mode(world, e, false),
        _ => {}
    }
}

/// port: PagerEntity.SetOff
#[crate::probe::hit]
fn pager_set_off(world: &mut World, e: Entity) {
    ctx::set(world, e, ON, false);
}

/// port: PagerEntity.SetSilentMode — `Flag_Silent`.
#[crate::probe::hit]
fn pager_set_silent_mode(world: &mut World, e: Entity, wants_silent: bool) {
    ctx::set(world, e, RESERVED1, wants_silent);
}

/// port: MobileInventoryEntity.SetSilentMode — `Flag_Silent`.
#[crate::probe::hit]
fn phone_set_silent_mode(world: &mut World, e: Entity, wants_silent: bool) {
    ctx::set(world, e, RESERVED2, wants_silent);
}

/// port: ItemModAssociatedEntityMobile.ServerCommand
#[crate::probe::hit]
pub(super) fn phone(world: &mut World, cmd: Cmd, command: &str) {
    let Some(e) = cmd.item(world).and_then(|i| entity_of(world, &i)) else { return };
    match command {
        "silenton" => phone_set_silent_mode(world, e, true),
        "silentoff" => phone_set_silent_mode(world, e, false),
        _ => {}
    }
}

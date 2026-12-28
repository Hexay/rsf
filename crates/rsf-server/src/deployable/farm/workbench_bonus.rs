//! What a bench's upgrades add to each craft (the recycle bin's refund, the efficiency upgrade's
//! extra item), and the bin's own loot panel.

use bevy_ecs::prelude::*;

use super::workbench_upgrades::{self as upgrades, installed};
use crate::base::flags::OPEN;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::inventory::create_item;
use crate::entity::rpc_server::RpcError;
use crate::item::Item;
use crate::loot::player_loot::{LootRef, add_container, send_immediate};
use crate::loot::{LootInventory, panel};
use crate::math::mathf::floor_to_int;
use crate::rand;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprint;
use crate::truth::workbench_upgrade::Efficiency;

const REFUND: &str = "ItemModWorkbenchRecycleBin.GetBonusItems";
const EFFICIENCY: &str = "ItemModWorkbenchEfficiency.GetBonusItems";

/// port: Workbench.ApplyUpgradesToCraftedItem — only the defensive upgrade does anything: armor slots.
#[crate::probe::hit(vector = super::workbench_vector::apply_upgrades)]
pub fn apply_upgrades(world: &mut World, bench: Entity, crafted: &mut Item) {
    for bonus in installed(world, bench).into_iter().filter_map(|(_, u)| u.armor_slots) {
        crate::item_create::add_armor_slots(world, crafted, bonus);
    }
}

/// port: Workbench.GiveBonusItems —`made`: the task's `amount + numCrafted`. Each upgrade in slot
/// order creates all its items, then gives them: into the bin, else to the crafter, else dropped.
#[crate::probe::hit]
pub fn give_bonus_items(world: &mut World, bench: Entity, crafter: Entity, bp: &Blueprint, made: i32, crafted: &Item) {
    for (uid, upgrade) in installed(world, bench) {
        let bonus = match (upgrade.refund, &upgrade.efficiency) {
            (Some(max), _) => refund(world, bp, max),
            (_, Some(e)) => extra_item(world, e, made, crafted).into_iter().collect(),
            _ => continue,
        };
        for mut item in bonus {
            crate::item_create::virgin_spawn(world, &mut item, true);
            crate::item_create::set_ownership_by(world, &mut item, crafter, crate::craft::update::OWNERSHIP_CRAFTED);
            let rest = if upgrade.refund.is_some() { into_bin(world, bench, uid, item) } else { Some(item) };
            if let Some(item) = rest
                && let Err(item) = crate::gather::give::place(world, crafter, item, |c, defs, item| c.give(defs, item, None))
            {
                crate::craft::update::drop_item(world, crafter, item);
            }
        }
    }
}

/// port: ItemModWorkbenchRecycleBin.GetBonusItems
#[crate::probe::hit]
fn refund(world: &mut World, bp: &Blueprint, max_fraction: f32) -> Vec<Item> {
    let mut out = Vec::new();
    for (itemid, amount) in bp.ingredients() {
        let Some(short) = world.resource::<ItemDefinitions>().get(itemid).map(|d| d.shortname.clone()) else { continue };
        let x = amount as f32 * rand::range(world, REFUND, 0.0, max_fraction);
        let mut n = floor_to_int(x);
        let left = x - n as f32;
        // C#'s float.Epsilon is the smallest denormal
        if left > f32::from_bits(1) && rand::range(world, REFUND, 0.0, 1.0) <= left {
            n += 1;
        }
        if n > 0
            && let Some(mut item) = create_item(world, &short)
        {
            item.amount = n;
            out.push(item);
        }
    }
    rand::end_call(world, REFUND);
    out
}

/// port: ItemModWorkbenchEfficiency.GetBonusItems
#[crate::probe::hit]
fn extra_item(world: &mut World, e: &Efficiency, made: i32, crafted: &Item) -> Option<Item> {
    let short = world.resource::<ItemDefinitions>().get(crafted.itemid)?.shortname.clone();
    if made <= 1 || e.excluded.contains(&short) || rand::value(world, EFFICIENCY) > e.bonus_chance {
        return None;
    }
    let mut item = create_item(world, &short)?;
    (item.amount, item.skin) = (crafted.amount, crafted.skin);
    Some(item)
}

/// port: ItemModWorkbenchRecycleBin.TryGiveBonusItem — what the bin `uid` has no room for comes back.
#[crate::probe::hit(vector = super::workbench_vector::try_give_bonus_item)]
pub(super) fn into_bin(world: &mut World, bench: Entity, uid: u64, item: Item) -> Option<Item> {
    let (id, held) = (item.uid, item.held_entity);
    let slot = world.get::<LootInventory>(bench).and_then(|c| c.0.find(uid));
    let taken = slot.and_then(|i| world.get_mut::<LootInventory>(bench)?.0.items[i].contents.take());
    let (Some(i), Some(mut bin)) = (slot, taken) else { return Some(item) };
    let rest = crate::loot::place::move_or_rest(world, Some(bench), &mut bin, item);
    let kept = bin.find(id).is_some();
    if let Some(mut c) = world.get_mut::<LootInventory>(bench) {
        c.0.items[i].contents = Some(bin);
    }
    if kept && held != 0 {
        crate::entity::nested_loot::entered_box(world, None, bench, id);
    }
    rest
}

/// port: Workbench.RPC_OpenRecycleBin — the bin's contents alone in the `generic_resizable` panel.
#[crate::probe::hit]
pub fn open_recycle_bin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (bench, player) = (rpc.target, rpc.player);
    let lootable = ctx::prefab(world, bench).and_then(|p| p.fields.storage.as_ref()).is_some_and(|s| s.is_lootable);
    if !lootable || super::bench::is_static(world, bench) || !crate::loot::pickup::can_interact(world, player) {
        rpc.reject("not lootable, static or CanInteract");
        return Ok(());
    }
    let Some(bin) = recycle_bin(world, bench).and_then(|uid| contents_uid(world, bench, uid)) else {
        rpc.reject("no recycle bin upgrade");
        return Ok(());
    };
    if !crate::base::storage::can_open(world, player, bench) {
        return Ok(());
    }
    panel::clear(world, player);
    panel::start_looting(world, player, bench);
    ctx::set_local(world, bench, OPEN, true);
    add_container(world, player, LootRef::Contents(bench, bin));
    send_immediate(world, player);
    panel::open_panel(world, player, "generic_resizable");
    ctx::update(world, bench);
    Ok(())
}

/// port: Workbench.GetRecycleBinUpgradeItem — its uid.
#[crate::probe::hit]
fn recycle_bin(world: &World, bench: Entity) -> Option<u64> {
    installed(world, bench).into_iter().find(|(_, u)| u.refund.is_some()).map(|(uid, _)| uid)
}

fn contents_uid(world: &World, bench: Entity, uid: u64) -> Option<u64> {
    let c = &world.get::<LootInventory>(bench)?.0;
    c.items[c.find(uid)?].contents.as_ref().map(|n| n.uid)
}

/// port: Workbench.HasTechTreeBypassUpgrade
#[crate::probe::hit]
pub fn has_tech_tree_bypass(world: &World, bench: Entity) -> bool {
    installed(world, bench).iter().any(|(_, u)| u.prototype.is_some())
}

/// port: Workbench.GetTechTreeFailChance
#[crate::probe::hit]
pub fn tech_tree_fail_chance(world: &World, bench: Entity) -> f32 {
    installed(world, bench).iter().filter_map(|(_, u)| u.prototype).fold(0.0, |n, (_, chance)| crate::math::mathf::max(n, chance))
}

/// port: Workbench.GetBypassCostMultiplier
#[crate::probe::hit]
pub fn bypass_cost_multiplier(world: &World, bench: Entity) -> f32 {
    installed(world, bench).iter().filter_map(|(_, u)| u.prototype).fold(1.0, |n, (cost, _)| n * cost)
}

/// The world boxes the upgrades installed in `bench` keep free of building: RefreshPreventBuildingZones'
/// active volumes.
pub fn prevent_building_zones(world: &World, bench: Entity) -> Vec<rsf_physics::vanilla::Obb> {
    let Some(prefab) = ctx::prefab(world, bench).map(|p| p.id) else { return Vec::new() };
    let ids: Vec<i32> = world.get::<LootInventory>(bench).into_iter().flat_map(|c| &c.0.items).map(|i| i.itemid).collect();
    ids.into_iter().flat_map(|id| upgrades::clearance_boxes(world, bench, prefab, id)).collect()
}

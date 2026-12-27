//! A live bench's upgrades. `cachedServerUpgrades` is rebuilt at every change in vanilla, so it is
//! read off the inventory here (`workbench_port` holds the arithmetic).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::vanilla::Obb;

use super::workbench_port::{self as port, BenchTriggers, CachedUpgrade, UpgradeMod};
use crate::building::volume;
use crate::conn::convars;
use crate::deployable::ctx::{self, Args};
use crate::item::container::{Accept, ItemContainer};
use crate::item::Item;
use crate::loot::LootInventory;
use crate::metabolism::environment::ComfortTrigger;
use crate::truth::ItemDefinitions;
use crate::truth::components::TriggerBox;
use crate::truth::workbench_upgrade::UpgradeDef;

/// `Layers.Mask.Deployed`.
const DEPLOYED: i32 = 256;

/// `Workbench.upgradeSlotCount` of `e`'s prefab, 4 (the field initializer) without one.
pub fn upgrade_slot_count(world: &World, e: Entity) -> i32 {
    constant(world, e, "upgradeSlotCount").and_then(|v| v.as_i64()).map_or(4, |v| v as i32)
}

fn constant(world: &World, e: Entity, field: &str) -> Option<serde_json::Value> {
    ctx::prefab(world, e)?.consts.get(field).cloned()
}

fn flag(world: &World, e: Entity, field: &str) -> bool {
    constant(world, e, field).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// The `canAcceptItem` of `e`'s inventory.
pub fn accept(world: &World, e: Entity) -> Accept {
    Accept::Workbench {
        level: crate::craft::workbench::workbench_level(world, e).unwrap_or(0),
        upgrade_slots: upgrade_slot_count(world, e),
        fixed: flag(world, e, "Static"),
    }
}

/// port: Workbench.IsUpgradeSlot
#[crate::probe::hit]
pub fn is_upgrade_slot(slot: i32, upgrade_slot_count: i32) -> bool {
    slot >= 2 && slot < port::required_inventory_slots(upgrade_slot_count)
}

/// port: Workbench.ItemFilter — all but its last question, the clearance (`blocked_by_clearance`: it
/// needs the world).
#[crate::probe::hit(vector = super::workbench_vector::item_filter)]
pub fn item_filter(c: &ItemContainer, defs: &ItemDefinitions, item: &Item, target: i32) -> bool {
    let Accept::Workbench { level, upgrade_slots, fixed } = c.accept else { return false };
    if !is_upgrade_slot(target, upgrade_slots) || fixed {
        return false;
    }
    let filled = c.slot(target).is_some_and(|i| c.items[i].contents.as_ref().is_some_and(|n| !n.items.is_empty()));
    let upgrade = defs.get(item.itemid).and_then(|d| d.workbench_upgrade.as_deref());
    !filled && upgrade.is_some_and(|u| can_install(c, u, item.itemid, target, level, upgrade_slots))
}

/// port: ItemModWorkbenchUpgrade.CanInstallInWorkbench — the bench's level, and no other upgrade slot
/// holding the same item (the moved one itself counts in its old slot).
#[crate::probe::hit(vector = super::workbench_vector::can_install)]
pub(super) fn can_install(c: &ItemContainer, u: &UpgradeDef, itemid: i32, target: i32, level: i32, upgrade_slots: i32) -> bool {
    !(u.minimum_level > 0 && level < u.minimum_level)
        && !(2..port::required_inventory_slots(upgrade_slots)).any(|i| i != target && c.slot(i).is_some_and(|k| c.items[k].itemid == itemid))
}

/// Item.MoveToContainer's search with slot -1: the first free slot the filter takes.
pub fn first_free_slot(c: &ItemContainer, defs: &ItemDefinitions, item: &Item) -> Option<i32> {
    (0..c.capacity).find(|&s| c.slot(s).is_none() && c.can_accept_item(defs, item, s))
}

/// Each slot's item id, up to `RequiredInventorySlots`.
fn slot_ids(c: &ItemContainer, upgrade_slots: i32) -> Vec<Option<i32>> {
    (0..port::required_inventory_slots(upgrade_slots)).map(|s| c.slot(s).map(|i| c.items[i].itemid)).collect()
}

/// port: Workbench.SaveUpgrades — a bench without slots (static) has only empty ones.
#[crate::probe::hit]
pub fn saved_ids(world: &World, e: Entity) -> Vec<i32> {
    let n = upgrade_slot_count(world, e);
    let slots = world.get::<LootInventory>(e).map(|c| slot_ids(&c.0, n)).unwrap_or_default();
    port::save_upgrades(&slots, n)
}

/// `Workbench.InstalledUpgradeCount` of the live bench.
pub fn installed_upgrade_count(world: &World, e: Entity) -> i32 {
    let n = upgrade_slot_count(world, e);
    port::installed_upgrade_count(world.get::<LootInventory>(e).map(|c| slot_ids(&c.0, n)).as_deref(), n)
}

/// `cachedServerUpgrades` with each upgrade item's uid, in slot order.
pub fn installed(world: &World, e: Entity) -> Vec<(u64, UpgradeDef)> {
    let Some(c) = world.get::<LootInventory>(e).map(|c| &c.0) else { return Vec::new() };
    let defs = world.resource::<ItemDefinitions>();
    let of = |s: i32| {
        let i = &c.items[c.slot(s)?];
        Some((i.uid, defs.get(i.itemid)?.workbench_upgrade.as_deref()?.clone()))
    };
    (2..port::required_inventory_slots(upgrade_slot_count(world, e))).filter_map(of).collect()
}

fn cache(world: &World, e: Entity) -> Vec<CachedUpgrade> {
    let n = upgrade_slot_count(world, e);
    let slots = world.get::<LootInventory>(e).map(|c| slot_ids(&c.0, n));
    let level = crate::craft::workbench::workbench_level(world, e).unwrap_or(0);
    let io = flag(world, e, "isIOBench");
    let defs = world.resource::<ItemDefinitions>();
    port::rebuild_upgrade_cache(slots.as_deref(), n, |id| Some(mod_at(defs.get(id)?.workbench_upgrade.as_deref()?, level, io)))
}

/// The getters of `u` on a bench of `level` (`GetHealthBonusForWorkbench`: an unknown level is 1).
fn mod_at(u: &UpgradeDef, level: i32, io: bool) -> UpgradeMod {
    let row = match (io, level) {
        (true, _) => 3,
        (_, 2) => 1,
        (_, 3) => 2,
        _ => 0,
    };
    UpgradeMod {
        tech_tree_cost_multiplier: u.tech_tree_cost,
        range_multiplier: u.range,
        min_comfort_level: u.min_comfort,
        reinforced_health_bonus: u.reinforced.map(|b| b[row]),
    }
}

/// port: Workbench.GetTechTreeCostMultiplier
#[crate::probe::hit]
pub fn tech_tree_cost_multiplier(world: &World, bench: Entity) -> f32 {
    port::calculate_tech_tree_cost_multiplier(&cache(world, bench))
}

/// port: Workbench.GetCraftSpeedMultiplier — of a task with `amount` left and `num_crafted` made.
#[crate::probe::hit]
pub fn craft_speed_multiplier(world: &World, bench: Entity, amount: i32, num_crafted: i32) -> f32 {
    let defs = world.resource::<ItemDefinitions>();
    let of = |c: &CachedUpgrade| defs.get(c.itemid)?.workbench_upgrade.as_ref()?.accelerated;
    cache(world, bench).iter().filter_map(of).fold(1.0, |n, a| n * accelerated(a, amount, num_crafted))
}

/// port: ItemModWorkbenchAccelerated.GetCraftSpeedMultiplier
#[crate::probe::hit]
fn accelerated((per_item, max): (f32, f32), amount: i32, num_crafted: i32) -> f32 {
    if amount <= 1 && num_crafted == 0 {
        return 1.0;
    }
    crate::math::mathf::clamp(1.0 - per_item * num_crafted as f32, max, 1.0)
}

/// port: Workbench.OnItemAddedOrRemoved — an upgrade came into or left upgrade slot `position` of
/// `e`; anything else is none of its business. The item is already in or out of the inventory.
#[crate::probe::hit(vector = super::workbench_vector::on_item_added_or_removed)]
pub fn on_item_added_or_removed(world: &mut World, e: Entity, itemid: i32, position: i32, added: bool) {
    if !ctx::is(world, e, "Workbench") || !is_upgrade_slot(position, upgrade_slot_count(world, e)) {
        return;
    }
    let Some(upgrade) = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.workbench_upgrade.clone()) else { return };
    on_upgrade_added_or_removed(world, e, &upgrade, added);
}

/// port: Workbench.OnUpgradeAddedOrRemoved — the install effect, the runtime upgrades, the cost
/// multiplier to the group, the bench. NotifyUpgradeInstalled/Removed: no upgrade overrides them.
/// inlines: Workbench.DoUpgradeEffect, Workbench.RebuildUpgradeCache, Workbench.RefreshReinforcedHealth, Workbench.RefreshCraftRange, Workbench.RefreshComfort, Workbench.RefreshServerPreventBuildingZones, Workbench.CalculateTechTreeCostMultiplier
#[crate::probe::hit(vector = super::workbench_vector::on_upgrade_added_or_removed)]
pub(super) fn on_upgrade_added_or_removed(world: &mut World, e: Entity, upgrade: &UpgradeDef, added: bool) {
    if added
        && let Some(path) = upgrade.install_effect.as_deref()
        && let Some(at) = world.get::<crate::entity::Transform>(e).map(|t| t.position)
    {
        crate::combat::effects::run_at(world, path, at.into(), Vec3::ZERO, 0);
    }
    refresh_runtime_upgrades(world, e);
    let multiplier = tech_tree_cost_multiplier(world, e);
    ctx::rpc_group(world, e, "RPC_TechTreeMultiplier", Args::new().f32(multiplier));
    ctx::update_now(world, e);
}

/// Workbench.RefreshRuntimeUpgrades; the craft range is computed where it is read (`craft_trigger`).
/// So are the prevent-building zones (`workbench_bonus::prevent_building_zones`), off the dumped boxes.
pub fn refresh_runtime_upgrades(world: &mut World, e: Entity) {
    let start = ctx::prefab(world, e).and_then(|p| p.start_health).unwrap_or(0.0);
    let cache = cache(world, e);
    if !cache.is_empty() {
        crate::truth::bones::get(world);
    }
    if let Some(max) = port::refresh_reinforced_health(&cache, start) {
        crate::combat::health_port::override_max_health(world, e, max, true, max <= 0.0);
    }
    refresh_comfort(world, e, &cache);
}

/// `original`, the prefab's `TriggerWorkbench` box, as RefreshCraftRange leaves it for the upgrades in `bench`.
pub fn craft_trigger(world: &World, bench: Entity, original: TriggerBox) -> TriggerBox {
    if world.get::<LootInventory>(bench).is_none_or(|c| c.0.items.is_empty()) {
        return original;
    }
    let (size, center) = (original.size, original.center);
    let mut t = BenchTriggers::default();
    port::cache_original_trigger_values(&mut t, Some(([size.x, size.y, size.z], [center.x, center.y, center.z])), None);
    port::refresh_craft_range(&mut t, &cache(world, bench), true);
    let v = |[x, y, z]: [f32; 3]| rsf_physics::v3(x, y, z);
    TriggerBox { size: v(t.craft_size), center: v(t.craft_center), ..original }
}

/// RefreshComfort on the prefab's `upgradeComfortTrigger`, inactive until an upgrade comforts.
fn refresh_comfort(world: &mut World, e: Entity, cache: &[CachedUpgrade]) {
    let Some(source) = ctx::prefab(world, e).and_then(|p| p.components.trigger("TriggerComfort").cloned()) else { return };
    let float = |v: &serde_json::Value| v.as_f64().map(|f| f as f32);
    let at = |v: &serde_json::Value| Some(rsf_physics::v3(float(&v["x"])?, float(&v["y"])?, float(&v["z"])?));
    let (Some(base), Some(min_comfort_range), Some(size)) = (float(&source["baseComfort"]), float(&source["minComfortRange"]), float(&source["triggerSize"])) else { return };
    let (Some(position), Some(scale_y)) = (at(&source["$position"]), float(&source["$lossyScale"]["y"])) else { return };
    let radius = float(&source["$colliders"][0]["radius"]);
    let scaled = convars::flag(world, "workbench.scalecomfortradius", true);
    let radius_scale = convars::float(world, "workbench.comfortradiusscale", 0.95);
    let mut t = BenchTriggers { comfort_trigger_size: size, ..Default::default() };
    port::cache_original_trigger_values(&mut t, None, Some((base, radius)));
    port::refresh_comfort(&mut t, cache, radius.is_some(), scaled, radius_scale, scale_y);
    if !t.comfort_active {
        if let Some(mut c) = world.get_mut::<ComfortTrigger>(e) {
            c.on = false;
        }
        return;
    }
    let offset = crate::entity::bounds::rotation_of(world, e).rotate(position);
    world.entity_mut(e).insert(ComfortTrigger { trigger_size: t.comfort_trigger_size, base_comfort: t.comfort_base, min_comfort_range, offset, on: true });
}

/// port: Workbench.IsUpgradeBlockedByClearanceZoneInternal — another deployed entity's own
/// Prevent_Building volume reaches into the box the upgrade needs.
/// TODO(exact): the answer kept for the rest of the frame.
#[crate::probe::hit(vector = super::workbench_vector::blocked_by_clearance)]
pub fn blocked_by_clearance(world: &mut World, bench: Entity, itemid: i32) -> bool {
    if !ctx::is(world, bench, "Workbench") || convars::flag(world, "workbench.skipclearancechecks", false) {
        return false;
    }
    crate::truth::bones::get(world);
    let world = &*world;
    let Some(prefab) = ctx::prefab(world, bench).map(|p| p.id) else { return false };
    clearance_boxes(world, bench, prefab, itemid).iter().any(|test| {
        let r = crate::building::geom::magnitude(test.extents) + 0.25;
        crate::weapons::explosive::radius::vis_entities(world, test.position, r, DEPLOYED)
            .into_iter()
            .filter(|&o| o != bench && crate::entity::networkable_port::get_parent_entity(world, o) != Some(bench))
            .any(|o| volume::prevents_building_in(world, o, prefab, test))
    })
}

/// The `preventBuildingVolume`s of the bench's visual points for `itemid`, in the world.
pub(super) fn clearance_boxes(world: &World, bench: Entity, prefab: u32, itemid: i32) -> Vec<Obb> {
    let points = constant(world, bench, "cachedUpgradeVisualPoints");
    let Some(shortname) = world.resource::<ItemDefinitions>().get(itemid).map(|d| format!("item:{}", d.shortname)) else { return Vec::new() };
    let boxes = world.get_resource::<crate::truth::bones::Bones>().and_then(|b| Some(&b.0.get(&prefab)?.prevent_boxes));
    let Some(at) = world.get::<crate::entity::Transform>(bench).map(|t| Vec3::from(t.position)) else { return Vec::new() };
    let (rot, scale) = (crate::entity::bounds::rotation_of(world, bench), crate::entity::bounds::scale_of(world, bench));
    let named = |p: &serde_json::Value| p["preventBuildingVolume"].as_str()?.strip_prefix("BoxCollider:").and_then(|n| boxes?.get(n).copied());
    let points = points.as_ref().and_then(|p| p.as_array()).into_iter().flatten();
    points
        .filter(|p| p["upgradeItem"].as_str() == Some(shortname.as_str()))
        .filter_map(named)
        .map(|b| {
            let local = b.pose.pos + b.pose.rot.rotate(b.center);
            crate::building::geom::obb_sized(at + rot.rotate(local.mul_elem(scale)), b.size.mul_elem(scale), rot.mul_native(b.pose.rot))
        })
        .collect()
}

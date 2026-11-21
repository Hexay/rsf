//! `Workbench` upgrade-slot bookkeeping (Workbench.cs:141-163, 471-532, 556-644, 719-727, 798-801,
//! 1025-1033, 1086-1130). Breadth pass: unwired. Upgrade items' `ItemModWorkbenchUpgrade` values
//! aren't in the truth dump, so each installed upgrade's mod comes in as `UpgradeMod`.

use rsf_proto::generated::protobuf::Workbench as ProtoWorkbench;

/// The `ItemModWorkbenchUpgrade` getters a bench reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UpgradeMod {
    pub tech_tree_cost_multiplier: f32,
    pub range_multiplier: f32,
    pub min_comfort_level: f32,
    /// `ItemModWorkbenchReinforced.GetHealthBonusForWorkbench(level, isIO)`; None = not reinforced.
    pub reinforced_health_bonus: Option<f32>,
}

/// `cachedServerUpgrades` entry: the slot item's id and its mod.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CachedUpgrade {
    pub itemid: i32,
    pub upgrade: UpgradeMod,
}

/// The trigger values `CacheOriginalTriggerValues` keeps, and what the Refresh* write back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchTriggers {
    pub original_craft_trigger_size: [f32; 3],
    pub original_craft_trigger_center: [f32; 3],
    pub craft_trigger_cached: bool,
    pub original_comfort_base_value: f32,
    pub original_comfort_trigger_radius: f32,
    pub craft_size: [f32; 3],
    pub craft_center: [f32; 3],
    pub comfort_active: bool,
    pub comfort_base: f32,
    pub comfort_radius: f32,
    pub comfort_trigger_size: f32,
}

impl Default for BenchTriggers {
    fn default() -> Self {
        Self {
            original_craft_trigger_size: [0.0; 3],
            original_craft_trigger_center: [0.0; 3],
            craft_trigger_cached: false,
            original_comfort_base_value: -1.0,
            original_comfort_trigger_radius: -1.0,
            craft_size: [0.0; 3],
            craft_center: [0.0; 3],
            comfort_active: false,
            comfort_base: 0.0,
            comfort_radius: 0.0,
            comfort_trigger_size: 0.0,
        }
    }
}

/// port: Workbench.RequiredInventorySlots — 2 + `UpgradeSlotCount`.
#[crate::probe::hit]
pub fn required_inventory_slots(upgrade_slot_count: i32) -> i32 {
    2 + rsf_io::items::workbench_upgrade_slot_count(upgrade_slot_count)
}

/// port: Workbench.InstalledUpgradeCount — occupied slots 2..`RequiredInventorySlots`.
/// `slots[i]` = slot i's item id (None empty); None inventory = 0.
#[crate::probe::hit]
pub fn installed_upgrade_count(slots: Option<&[Option<i32>]>, upgrade_slot_count: i32) -> i32 {
    let Some(slots) = slots else { return 0 };
    (2..required_inventory_slots(upgrade_slot_count) as usize).filter(|&i| slots.get(i).copied().flatten().is_some()).count() as i32
}

/// port: Workbench.SaveUpgrades — each upgrade slot's item id, 0 when empty.
#[crate::probe::hit]
pub fn save_upgrades(slots: &[Option<i32>], upgrade_slot_count: i32) -> Vec<i32> {
    (2..required_inventory_slots(upgrade_slot_count) as usize).map(|i| slots.get(i).copied().flatten().unwrap_or(0)).collect()
}

/// port: Workbench.Save — after `base.Save`: `workbench` when it has an inventory
/// (`building::block::save` is the live copy).
#[crate::probe::hit]
pub fn save(slots: Option<&[Option<i32>]>, upgrade_slot_count: i32) -> Option<ProtoWorkbench> {
    slots.map(|s| ProtoWorkbench { upgrade_item_ids: save_upgrades(s, upgrade_slot_count) })
}

/// port: Workbench.Load — `base.Load` only.
#[crate::probe::hit]
pub fn load() {}

/// port: Workbench.ServerInit — `inventorySlots` raised to `RequiredInventorySlots` (before
/// base.ServerInit); then `originalMaxHealth = startHealth` and the trigger cache. Returns
/// (inventorySlots, originalMaxHealth). TODO(exact): `inventory.canAcceptItem = ItemFilter`.
#[crate::probe::hit]
pub fn server_init(inventory_slots: i32, upgrade_slot_count: i32, start_health: f32, t: &mut BenchTriggers, craft_box: Option<([f32; 3], [f32; 3])>, comfort: Option<(f32, Option<f32>)>) -> (i32, f32) {
    let slots = inventory_slots.max(required_inventory_slots(upgrade_slot_count));
    cache_original_trigger_values(t, craft_box, comfort);
    (slots, start_health)
}

/// port: Workbench.CacheOriginalTriggerValues — `craft_box` = the WorkbenchTrigger's BoxCollider
/// (size, center); `comfort` = the upgrade comfort trigger's `baseComfort` and collider radius.
#[crate::probe::hit]
pub fn cache_original_trigger_values(t: &mut BenchTriggers, craft_box: Option<([f32; 3], [f32; 3])>, comfort: Option<(f32, Option<f32>)>) {
    if let Some((size, center)) = craft_box.filter(|_| !t.craft_trigger_cached) {
        t.original_craft_trigger_size = size;
        t.original_craft_trigger_center = center;
        t.craft_trigger_cached = true;
    }
    if let Some((base, radius)) = comfort.filter(|_| t.original_comfort_base_value < 0.0) {
        t.original_comfort_base_value = base;
        if let Some(r) = radius {
            t.original_comfort_trigger_radius = r;
        }
    }
}

/// port: Workbench.RebuildUpgradeCache — slots 2.. holding an item with an upgrade mod.
#[crate::probe::hit]
pub fn rebuild_upgrade_cache(slots: Option<&[Option<i32>]>, upgrade_slot_count: i32, upgrade_of: impl Fn(i32) -> Option<UpgradeMod>) -> Vec<CachedUpgrade> {
    let Some(slots) = slots else { return Vec::new() };
    (2..required_inventory_slots(upgrade_slot_count) as usize)
        .filter_map(|i| slots.get(i).copied().flatten())
        .filter_map(|itemid| upgrade_of(itemid).map(|upgrade| CachedUpgrade { itemid, upgrade }))
        .collect()
}

/// port: Workbench.GetRangeMultiplier — the upgrades' product.
#[crate::probe::hit]
pub fn get_range_multiplier(cache: &[CachedUpgrade]) -> f32 {
    cache.iter().fold(1.0, |n, c| n * c.upgrade.range_multiplier)
}

/// port: Workbench.CalculateTechTreeCostMultiplier — the upgrades' product.
#[crate::probe::hit]
pub fn calculate_tech_tree_cost_multiplier(cache: &[CachedUpgrade]) -> f32 {
    cache.iter().fold(1.0, |n, c| n * c.upgrade.tech_tree_cost_multiplier)
}

/// port: Workbench.GetMaxComfortOverride — the largest `GetMinComfortLevel`, at least 0.
#[crate::probe::hit]
pub fn get_max_comfort_override(cache: &[CachedUpgrade]) -> f32 {
    cache.iter().fold(0.0, |n, c| crate::math::mathf::max(n, c.upgrade.min_comfort_level))
}

/// port: Workbench.RefreshReinforcedHealth — the `OverrideMaxHealth` value: original + bonuses,
/// or 0 (no override); None when `originalMaxHealth <= 0` (untouched).
#[crate::probe::hit]
pub fn refresh_reinforced_health(cache: &[CachedUpgrade], original_max_health: f32) -> Option<f32> {
    if original_max_health <= 0.0 {
        return None;
    }
    let bonus: f32 = cache.iter().filter_map(|c| c.upgrade.reinforced_health_bonus).fold(0.0, |a, b| a + b);
    Some(if bonus > 0.0 { original_max_health + bonus } else { 0.0 })
}

/// port: Workbench.RefreshCraftRange — the craft box stretched along z by the range multiplier,
/// its centre moved by half the growth.
#[crate::probe::hit]
pub fn refresh_craft_range(t: &mut BenchTriggers, cache: &[CachedUpgrade], has_trigger_box: bool) {
    if !t.craft_trigger_cached || !has_trigger_box {
        return;
    }
    let m = get_range_multiplier(cache);
    let [sx, sy, sz] = t.original_craft_trigger_size;
    let [cx, cy, cz] = t.original_craft_trigger_center;
    let grow = sz * (m - 1.0);
    t.craft_size = [sx, sy, sz * m];
    t.craft_center = [cx, cy, cz + grow * 0.5];
}

/// port: Workbench.RefreshComfort — the comfort trigger is active only with a comfort override;
/// `scale_comfort_radius`/`comfort_radius_scale` = `workbench.scalecomfortradius`/`comfortradiusscale`,
/// `scale_y` = the trigger's `localScale.y`.
#[crate::probe::hit]
pub fn refresh_comfort(t: &mut BenchTriggers, cache: &[CachedUpgrade], has_collider: bool, scale_comfort_radius: bool, comfort_radius_scale: f32, scale_y: f32) {
    let o = get_max_comfort_override(cache);
    t.comfort_active = o > 0.0;
    if !t.comfort_active {
        return;
    }
    let a = if t.original_comfort_base_value >= 0.0 { t.original_comfort_base_value } else { 0.0 };
    t.comfort_base = crate::math::mathf::max(a, o);
    if t.original_comfort_trigger_radius > 0.0 {
        let n = if scale_comfort_radius { get_range_multiplier(cache) } else { 1.0 };
        let n2 = if n > 1.0 { n * comfort_radius_scale } else { 1.0 };
        if has_collider {
            t.comfort_radius = t.original_comfort_trigger_radius * n2;
            t.comfort_trigger_size = t.comfort_radius * scale_y;
        }
    }
}

/// port: Workbench.RefreshServerPreventBuildingZones — the installed upgrade definitions, distinct,
/// for `RefreshPreventBuildingZones`; None when the bench has no upgrade visual points.
/// TODO(exact): `RefreshPreventBuildingZones` (the zones' colliders) isn't ported.
#[crate::probe::hit]
pub fn refresh_server_prevent_building_zones(cache: &[CachedUpgrade], has_visual_points: bool) -> Option<Vec<i32>> {
    if !has_visual_points {
        return None;
    }
    let mut defs = Vec::new();
    for c in cache {
        if !defs.contains(&c.itemid) {
            defs.push(c.itemid);
        }
    }
    Some(defs)
}

/// What `RefreshRuntimeUpgrades` changes besides `BenchTriggers`.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeUpgrades {
    pub max_health_override: Option<f32>,
    pub prevent_building_defs: Option<Vec<i32>>,
}

/// port: Workbench.RefreshRuntimeUpgrades — reinforced health, craft range, comfort, prevent zones.
#[crate::probe::hit]
#[allow(clippy::too_many_arguments)]
pub fn refresh_runtime_upgrades(t: &mut BenchTriggers, cache: &[CachedUpgrade], original_max_health: f32, has_trigger_box: bool, has_comfort_collider: bool, scale_comfort_radius: bool, comfort_radius_scale: f32, scale_y: f32, has_visual_points: bool) -> RuntimeUpgrades {
    let max_health_override = refresh_reinforced_health(cache, original_max_health);
    refresh_craft_range(t, cache, has_trigger_box);
    refresh_comfort(t, cache, has_comfort_collider, scale_comfort_radius, comfort_radius_scale, scale_y);
    RuntimeUpgrades { max_health_override, prevent_building_defs: refresh_server_prevent_building_zones(cache, has_visual_points) }
}

/// port: Workbench.PostServerLoad — after base: `On` off (network update), inventory unlocked,
/// the upgrade cache rebuilt; the caller then runs `refresh_runtime_upgrades`.
#[crate::probe::hit]
pub fn post_server_load(flags: &mut i32, slots: Option<&[Option<i32>]>, upgrade_slot_count: i32, upgrade_of: impl Fn(i32) -> Option<UpgradeMod>) -> Vec<CachedUpgrade> {
    *flags &= !crate::base::flags::ON;
    rebuild_upgrade_cache(slots, upgrade_slot_count, upgrade_of)
}

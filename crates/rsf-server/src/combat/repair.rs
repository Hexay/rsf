//! The hammer's repair: BaseCombatEntity.DoRepair and its cost (BuildingBlock: the grade's
//! `CostToBuild` at fraction 1; others: `repair.itemTarget`'s blueprint at 0.5). Types with their
//! own DoRepair or BuildCost (vehicles, siege, constructables) are not ported. No creative mode.

use bevy_ecs::prelude::*;

use crate::building::defs::{BuildingDefs, Cost, grade};
use crate::building::errors::show_toast;
use crate::building::{Block, Placed};
use crate::combat::hurt::{seconds_since_attacked, set_health};
use crate::entity::{NetworkDirty, Networkable};
use crate::truth::repair_fields::Repair;
use crate::truth::{ItemDefinitions, Prefabs};

const RECENTLY_DAMAGED: (&str, &str) = ("error_recentlydamaged", "Recently damaged, repairable in {0} seconds");
const NOT_DAMAGED: (&str, &str) = ("error_notdamaged", "Not damaged");
const FX_REPAIR: &str = "assets/bundled/prefabs/fx/build/repair.prefab";
const FX_FULL: &str = "assets/bundled/prefabs/fx/build/repair_full.prefab";
const FX_FAILED: &str = "assets/bundled/prefabs/fx/build/repair_failed.prefab";
/// Types whose DoRepair, BuildCost or cooldown differ (not ported).
const OWN_REPAIR: [&str; 9] = [
    "BallistaGun", "BoatBuildingBlock", "HotAirBalloonEquipment", "TrainCar", "PlayerHelicopter",
    "ConstructableEntity", "HotAirBalloon", "PlayerBoat", "BatteringRamHead",
];

/// port: BaseCombatEntity.DoRepair
#[crate::probe::hit]
pub fn do_repair(world: &mut World, player: Entity, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return };
    let r = prefab.fields.repair.clone();
    if !r.enabled {
        return;
    }
    if OWN_REPAIR.iter().any(|t| prefab.is(t)) {
        tracing::debug!("DoRepair: {} has its own repair (not ported)", prefab.type_name);
        return;
    }
    let decay_entity = prefab.is("DecayEntity");
    if crate::plugins::action_hooks::structure_repair(world, e, player) {
        return;
    }
    // GetDamageRepairCooldown
    let cooldown = 30.0;
    let since = seconds_since_attacked(world, e);
    if since <= cooldown {
        return failed(world, player, e, &r, RECENTLY_DAMAGED, &[format!("{:.0}", cooldown - since)]);
    }
    let max = crate::privilege::decay::max_health(world, e);
    let missing = max - crate::combat::state::health(world, e);
    let fraction = missing / max;
    if missing <= 0.0 || fraction <= 0.0 {
        return failed(world, player, e, &r, NOT_DAMAGED, &[]);
    }
    let Some(cost) = repair_cost(world, e, &r, fraction) else { return };
    let total: f32 = cost.iter().map(|c| c.amount).sum();
    let gain = if total > 0.0 {
        let have = |c: &Cost| (crate::building::pay::get_amount(world, player, c.itemid) as f32 / c.amount).clamp(0.0, 1.0);
        let mut ratio = cost.iter().map(have).fold(f32::INFINITY, f32::min);
        if ratio.is_nan() {
            ratio = 0.0;
        }
        ratio = ratio.min(50.0 / missing);
        if ratio <= 0.0 {
            effect(world, e, r.failed_effect.as_deref().unwrap_or(FX_FAILED));
            return crate::building::pay::send_failed_resources(world, player, &cost);
        }
        let mut taken = 0;
        for c in &cost {
            let items = crate::building::pay::take(world, player, c.itemid, (ratio * c.amount).ceil() as i32);
            let n: i32 = items.iter().map(|i| i.amount).sum();
            for item in &items {
                crate::building::pay::remove_item(world, item);
            }
            if n > 0 {
                taken += n;
                crate::entity::rpc::command(world, player, "note.inv", &[c.itemid.to_string(), (-n).to_string()]);
            }
        }
        missing * (taken as f32 / total)
    } else {
        missing
    };
    let health = (crate::combat::state::health(world, e) + gain).clamp(0.0, max);
    set_health(world, e, health);
    world.entity_mut(e).insert(NetworkDirty);
    if health >= max {
        effect(world, e, r.full_effect.as_deref().unwrap_or(FX_FULL));
        if decay_entity && let Some(mut d) = world.get_mut::<crate::privilege::decay::DecayState>(e) {
            d.decay_timer = 0.0;
        }
    } else {
        effect(world, e, r.effect.as_deref().unwrap_or(FX_REPAIR));
    }
}

/// port: BaseCombatEntity.OnRepairFailed — the failed effect, then the toast.
#[crate::probe::hit]
fn failed(world: &mut World, player: Entity, e: Entity, r: &Repair, phrase: (&str, &str), args: &[String]) {
    effect(world, e, r.failed_effect.as_deref().unwrap_or(FX_FAILED));
    show_toast(world, player, phrase, args);
}

fn effect(world: &mut World, e: Entity, path: &str) {
    let zero = rsf_physics::Vec3::ZERO;
    crate::combat::effects::run_on(world, path, e, 0, zero, zero, 0, 0);
}

/// port: BaseCombatEntity.RepairCost — each BuildCost item but `ignoreForRepair`,
/// `Max(RoundToInt(amount × RepairCostFraction × missing), 1)`, then
/// RepairBench.StripComponentRepairCost. `None`: no BuildCost.
#[crate::probe::hit]
pub fn repair_cost(world: &World, e: Entity, r: &Repair, missing: f32) -> Option<Vec<Cost>> {
    let defs = world.resource::<ItemDefinitions>();
    let (build, fraction) = match (world.get::<Block>(e), world.get::<Placed>(e)) {
        (Some(b), Some(p)) => {
            let g = p.construction.grade(b.grade, b.skin)?;
            let mult = world.resource::<crate::config::ServerConfig>().decay.cost_multiplier(b.grade);
            (world.resource::<BuildingDefs>().cost_to_build(&p.construction, g, grade::NONE, mult), 1.0)
        }
        _ => {
            let item = defs.by_name(r.item.as_deref()?)?.itemid;
            let bp = world.resource::<crate::truth::blueprints::Blueprints>().get(item)?;
            (bp.ingredients.iter().map(|&(itemid, amount)| Cost { itemid, amount }).collect(), 0.5)
        }
    };
    let ignore = r.ignore.as_deref().and_then(|n| defs.by_name(n)).map(|d| d.itemid);
    let mult = fraction * missing;
    let mut list: Vec<Cost> = build
        .into_iter()
        .filter(|c| Some(c.itemid) != ignore)
        .map(|c| Cost { itemid: c.itemid, amount: (round_to_int(c.amount * mult) as f32).max(1.0) })
        .collect();
    strip_component_cost(world, &mut list, mult);
    Some(list)
}

/// `Mathf.RoundToInt`: `Math.Round` (half to even).
fn round_to_int(v: f32) -> i32 {
    v.round_ties_even() as i32
}

/// port: RepairBench.StripComponentRepairCost — a component with a blueprint becomes its first
/// ingredient (`Max(amount × count × multiplier, 1)`, added to that ingredient's entry if listed).
#[crate::probe::hit]
pub fn strip_component_cost(world: &World, list: &mut Vec<Cost>, multiplier: f32) {
    let (defs, bps) = (world.resource::<ItemDefinitions>(), world.resource::<crate::truth::blueprints::Blueprints>());
    let mut i = 0;
    while i < list.len() {
        let c = list[i];
        if !defs.get(c.itemid).is_some_and(|d| d.repair_as_component) {
            i += 1;
            continue;
        }
        if let Some(&(first, amount)) = bps.get(c.itemid).and_then(|bp| bp.ingredients.first()) {
            let add = (amount * c.amount * multiplier).max(1.0);
            match list.iter_mut().find(|x| x.itemid == first) {
                Some(x) => x.amount += add,
                None => list.push(Cost { itemid: first, amount: add }),
            }
        }
        list.remove(i);
    }
}

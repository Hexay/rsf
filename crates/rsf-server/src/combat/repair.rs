//! The hammer's repair: BaseCombatEntity.DoRepair and its cost (BuildingBlock: the grade's
//! `CostToBuild` at fraction 1; others: `repair.itemTarget`'s blueprint at `RepairCostFraction`).
//! Per-type overrides: `repair_own`. No creative mode.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use crate::building::defs::{BuildingDefs, Cost, grade};
use crate::building::errors::show_toast;
use crate::building::{Block, Placed};
use super::repair_own::{self, Own};
use crate::combat::hurt::{seconds_since_attacked, set_health};
use crate::entity::{NetworkDirty, Networkable};
use crate::truth::blueprints::Blueprints;
use crate::truth::repair_fields::Repair;
use crate::truth::{ItemDefinitions, Prefabs};

const RECENTLY_DAMAGED: (&str, &str) = ("error_recentlydamaged", "Recently damaged, repairable in {0} seconds");
const NOT_DAMAGED: (&str, &str) = ("error_notdamaged", "Not damaged");
pub(super) const FX_REPAIR: &str = "assets/bundled/prefabs/fx/build/repair.prefab";
pub(super) const FX_FULL: &str = "assets/bundled/prefabs/fx/build/repair_full.prefab";
const FX_FAILED: &str = "assets/bundled/prefabs/fx/build/repair_failed.prefab";
fn prefab_of(world: &World, e: Entity) -> Option<&crate::truth::prefabs::PrefabInfo> {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
}

/// port: BaseCombatEntity.DoRepair, through the type's override (`repair_own`).
#[crate::probe::hit]
pub fn do_repair(world: &mut World, player: Entity, e: Entity) {
    let Some(info) = prefab_of(world, e) else { return };
    let (own, r) = (repair_own::dispatch(world, e, info), info.fields.repair.clone());
    let (cooldown, fraction, decay_entity) = (repair_own::cooldown(world, e), repair_own::cost_fraction(info), info.is("DecayEntity"));
    let (train, balloon) = (info.is("TrainCar"), info.is("HotAirBalloon"));
    match own {
        Own::Redirect(p) => return do_repair(world, player, p),
        Own::Refuse(phrase) => return failed(world, player, e, &r, phrase, &[]),
        Own::Skip => return,
        Own::Construct => return super::repair_construct::do_repair(world, player, e, &r),
        Own::Base => {}
    }
    base_do_repair(world, player, e, &r, Kind { cooldown, cost_fraction: fraction, decay_entity, balloon });
    if train {
        repair_own::train_car_revive(world, e);
    }
}

/// The type's answers to DoRepair's virtuals.
struct Kind {
    cooldown: f32,
    cost_fraction: f32,
    decay_entity: bool,
    balloon: bool,
}

fn base_do_repair(world: &mut World, player: Entity, e: Entity, r: &Repair, k: Kind) {
    let Kind { cooldown, cost_fraction, decay_entity, balloon } = k;
    if !r.enabled || world.get::<super::repair_enabled::RepairDisabled>(e).is_some() {
        return;
    }
    if crate::plugins::action_hooks::structure_repair(world, e, player) {
        return;
    }
    let since = seconds_since_attacked(world, e);
    if since <= cooldown {
        return failed(world, player, e, r, RECENTLY_DAMAGED, &[rsf_vectors::cs_format::fixed_single(cooldown - since, 0)]);
    }
    let max = crate::combat::health_port::max_health(world, e);
    let missing = max - crate::combat::state::health(world, e);
    let fraction = missing / max;
    if missing <= 0.0 || fraction <= 0.0 {
        return failed(world, player, e, r, NOT_DAMAGED, &[]);
    }
    let extra = if balloon { repair_own::balloon_equipment_cost(world, e) } else { Vec::new() };
    let Some(cost) = repair_cost(world, e, r, fraction, cost_fraction, extra) else { return };
    let total = total(&cost);
    let share = if total > 0.0 {
        let Some(takes) = takes(&cost, |id| crate::building::pay::get_amount(world, player, id), missing) else {
            effect(world, e, r.failed_effect.as_deref().unwrap_or(FX_FAILED));
            return crate::building::pay::send_failed_resources(world, player, &cost);
        };
        let mut taken = 0;
        for (itemid, amount) in takes {
            let items = crate::building::pay::take(world, player, itemid, amount);
            let n: i32 = items.iter().map(|i| i.amount).sum();
            for item in &items {
                crate::building::pay::remove_item(world, item);
            }
            if n > 0 {
                taken += n;
                crate::entity::rpc::command(world, player, "note.inv", &[itemid.to_string(), (-n).to_string()]);
            }
        }
        taken as f32 / total
    } else {
        1.0
    };
    let health = repaired(crate::combat::state::health(world, e), missing, share, max);
    set_health(world, e, health);
    world.entity_mut(e).insert(NetworkDirty);
    if health >= max {
        effect(world, e, r.full_effect.as_deref().unwrap_or(FX_FULL));
        if decay_entity && let Some(mut d) = world.get_mut::<crate::privilege::decay::DecayState>(e) {
            d.decay_timer = 0.0;
        }
    } else {
        effect(world, e, r.effect.as_deref().unwrap_or(FX_REPAIR));
        crate::io::tesla::on_repair(world, e);
    }
    crate::deployable::small::legacy_shelter::on_repair(world, e);
}

/// `list.Sum(x => x.amount)`: LINQ sums floats in double.
pub fn total(cost: &[Cost]) -> f32 {
    cost.iter().map(|c| f64::from(c.amount)).sum::<f64>() as f32
}

/// DoRepair's takes per cost entry: `Ceil(ratio × amount)`, ratio = the least held fraction
/// (clamped to 1, NaN → 0) capped at 50 hp; `None` (OnRepairFailedResources) at ratio 0.
pub fn takes(cost: &[Cost], have: impl Fn(i32) -> i32, missing: f32) -> Option<Vec<(i32, i32)>> {
    let mut ratio = cost.iter().map(|c| (have(c.itemid) as f32 / c.amount).mono_clamp(0.0, 1.0)).fold(f32::INFINITY, f32::min);
    if ratio.is_nan() {
        ratio = 0.0;
    }
    ratio = ratio.min(50.0 / missing);
    (ratio > 0.0).then(|| cost.iter().map(|c| (c.itemid, crate::math::mathf::ceil_to_int(ratio * c.amount))).collect())
}

/// `health += missing × share` through the setter's clamp; Mono evaluates the sum in double and
/// rounds once (1 ulp off in f32 on the repair vectors).
pub fn repaired(health: f32, missing: f32, share: f32, max: f32) -> f32 {
    ((f64::from(health) + f64::from(missing) * f64::from(share)) as f32).mono_clamp(0.0, max)
}

/// port: BaseCombatEntity.OnRepairFailed — the failed effect, then the toast.
#[crate::probe::hit]
fn failed(world: &mut World, player: Entity, e: Entity, r: &Repair, phrase: (&str, &str), args: &[String]) {
    effect(world, e, r.failed_effect.as_deref().unwrap_or(FX_FAILED));
    show_toast(world, player, phrase, args);
}

pub(super) fn effect(world: &mut World, e: Entity, path: &str) {
    let zero = rsf_physics::Vec3::ZERO;
    crate::combat::effects::run_on(world, path, e, 0, zero, zero, 0, 0);
}

/// port: BaseCombatEntity.RepairCost — each BuildCost item but `ignoreForRepair`,
/// `Max(RoundToInt(amount × RepairCostFraction × missing), 1)`, then
/// RepairBench.StripComponentRepairCost. A non-block's BuildCost is its `repair.itemTarget`'s
/// blueprint plus `extra` (HotAirBalloon's equipment) at `cost_fraction`. `None`: no BuildCost.
#[crate::probe::hit]
pub fn repair_cost(world: &World, e: Entity, r: &Repair, missing: f32, cost_fraction: f32, extra: Vec<Cost>) -> Option<Vec<Cost>> {
    let defs = world.resource::<ItemDefinitions>();
    let (build, fraction) = match (world.get::<Block>(e), world.get::<Placed>(e)) {
        (Some(b), Some(p)) => {
            let g = p.construction.grade(b.grade, b.skin)?;
            let mult = world.resource::<crate::config::ServerConfig>().decay.cost_multiplier(b.grade);
            (world.resource::<BuildingDefs>().cost_to_build(&p.construction, g, grade::NONE, mult), 1.0)
        }
        _ => {
            let own = item_build_cost(world, r);
            if own.is_none() && extra.is_empty() {
                return None;
            }
            (own.unwrap_or_default().into_iter().chain(extra).collect(), cost_fraction)
        }
    };
    let bps = world.resource::<crate::truth::blueprints::Blueprints>();
    Some(cost_list(&build, fraction, missing, r, defs, bps))
}

/// port: BaseCombatEntity.BuildCost — `repair.itemTarget.Blueprint`'s ingredients (an uncraftable
/// repair item's too); `None` without one.
#[crate::probe::hit]
pub fn item_build_cost(world: &World, r: &Repair) -> Option<Vec<Cost>> {
    let item = world.resource::<ItemDefinitions>().by_name(r.item.as_deref()?)?.itemid;
    let ingredients = world.resource::<crate::truth::blueprints::Blueprints>().item_ingredients(item)?;
    Some(ingredients.iter().map(|&(itemid, amount)| Cost { itemid, amount }).collect())
}

/// RepairCost from the BuildCost items, `RepairCostFraction` and the missing fraction.
pub fn cost_list(build: &[Cost], fraction: f32, missing: f32, r: &Repair, defs: &ItemDefinitions, bps: &Blueprints) -> Vec<Cost> {
    let ignore = r.ignore.as_deref().and_then(|n| defs.by_name(n)).map(|d| d.itemid);
    let mut list: Vec<Cost> = build
        .iter()
        .filter(|c| Some(c.itemid) != ignore)
        .map(|c| Cost { itemid: c.itemid, amount: (round_to_int(c.amount * fraction * missing) as f32).max(1.0) })
        .collect();
    strip_component_cost(defs, bps, &mut list, fraction * missing);
    list
}

use crate::math::mathf::round_to_int;

/// port: RepairBench.RepairAnItem's cost (`mustKnowBlueprint` off), taken; `false`: nothing to repair, or too little.
/// `GetRepairCostList`: an `ItemModRepair` with `canUseRepairBench` repairs for nothing.
#[crate::probe::port(ent = None, user = None)]
pub fn pay_item_repair(world: &mut World, player: Entity, item: &crate::item::Item) -> bool {
    let Some((condition, max)) = item.condition.filter(|(c, max)| c != max) else { return false };
    let fraction = (1.0 - condition / max) * 0.2;
    let (defs, bps) = (world.resource::<ItemDefinitions>(), world.resource::<Blueprints>());
    let Some(list) = bps.item_ingredients(item.itemid) else { return false };
    let Some(def) = defs.get(item.itemid).filter(|d| d.repairable) else { return false };
    let free = def.mod_fields("ItemModRepair").and_then(|m| m.get("canUseRepairBench")?.as_bool()).unwrap_or(false);
    let mut list: Vec<Cost> = list.iter().filter(|_| !free).map(|&(itemid, amount)| Cost { itemid, amount: round_to_int(amount) as f32 }).collect();
    strip_component_cost(defs, bps, &mut list, 1.0);
    list.retain(|c| defs.get(c.itemid).is_some_and(|d| d.category != "Component"));
    let costs: Vec<(i32, i32)> = list.iter().map(|c| (c.itemid, crate::math::mathf::ceil_to_int(c.amount * fraction))).collect();
    if costs.iter().any(|&(id, n)| crate::building::pay::get_amount(world, player, id) < n) {
        return false;
    }
    for (id, n) in costs {
        crate::building::pay::take(world, player, id, n);
    }
    true
}

/// port: RepairBench.StripComponentRepairCost — a component with a blueprint becomes its first
/// ingredient (`Max(amount × count × multiplier, 1)`, added to that ingredient's entry if listed).
#[crate::probe::hit]
pub fn strip_component_cost(defs: &ItemDefinitions, bps: &Blueprints, list: &mut Vec<Cost>, multiplier: f32) {
    let mut i = 0;
    while i < list.len() {
        let c = list[i];
        if !defs.get(c.itemid).is_some_and(|d| d.repair_as_component) {
            i += 1;
            continue;
        }
        if let Some(&(first, amount)) = bps.item_ingredients(c.itemid).and_then(<[_]>::first) {
            let add = (amount * c.amount * multiplier).max(1.0);
            match list.iter_mut().find(|x| x.itemid == first) {
                Some(x) => x.amount += add,
                None => list.push(Cost { itemid: first, amount: add }),
            }
        }
        list.remove(i);
    }
}

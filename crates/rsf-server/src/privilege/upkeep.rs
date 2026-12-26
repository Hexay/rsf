//! Upkeep: the cupboard's tax brackets, what a building costs per upkeep period
//! (`CalculateUpkeepCostAmounts`), how long its inventory covers that (`GetProtectedMinutes`), and
//! buying protection for one decay entity from the inventory (`PurchaseUpkeepTime`).

use bevy_ecs::prelude::*;

use super::convars::UpkeepConvars;
use super::cupboard::Privilege;
use super::defs::DecayDefs;
use super::lookup::building_id;
use crate::building::{Block, BuildingDefs, BuildingManager, Placed};
use crate::config::ServerConfig;
use crate::entity::Networkable;
use crate::loot::LootInventory;
use crate::truth::Prefabs;
use crate::truth::blueprints::Blueprints;

/// `(itemid, amount)`: `ItemAmount` with a fractional amount.
pub type Amounts = Vec<(i32, f32)>;

fn cv(world: &World) -> &UpkeepConvars {
    &world.resource::<ServerConfig>().upkeep
}

fn members(world: &World, building: u32) -> Vec<Entity> {
    world
        .get_resource::<BuildingManager>()
        .map_or_else(Vec::new, |m| m.members(building).to_vec())
}

pub fn is_door(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("Door"))
}

/// port: BuildingPrivlidge.CalculateTaxRate — the brackets' fractions averaged over `count`
/// (the door brackets past the second reuse bracket 1, as vanilla).
#[crate::probe::hit]
pub fn tax_rate(cv: &UpkeepConvars, count: usize, blocks: bool) -> f32 {
    if count == 0 {
        return if blocks {
            cv.cost_fraction[0]
        } else {
            cv.door_fraction[0]
        };
    }
    let mut left = count as i32;
    let mut sum = 0.0f32;
    for i in 0..4 {
        let (frac, cap) = if blocks {
            (
                cv.cost_fraction[i],
                if i < 3 { cv.block_count[i] } else { i32::MAX },
            )
        } else {
            let j = i.min(1);
            (
                cv.door_fraction[j],
                if i < 3 { cv.door_count[j] } else { i32::MAX },
            )
        };
        if left > 0 {
            let n = left.min(cap);
            left -= n;
            sum += n as f32 * frac;
        }
    }
    sum / count as f32
}

/// port: BuildingPrivlidge.CalculateBuildingTaxRate
#[crate::probe::hit]
fn building_tax_rate(world: &World, tc: Entity) -> f32 {
    let blocks = members(world, building_id(world, tc))
        .into_iter()
        .filter(|&e| world.get::<Block>(e).is_some())
        .count();
    if blocks == 0 {
        return cv(world).cost_fraction[0];
    }
    tax_rate(cv(world), blocks, true)
}

/// port: BuildingPrivlidge.CalculateDoorTaxRate
#[crate::probe::hit]
fn door_tax_rate(world: &World, tc: Entity) -> f32 {
    if !cv(world).use_door_upkeep_brackets {
        return building_tax_rate(world, tc);
    }
    let all = members(world, building_id(world, tc));
    if all.is_empty() {
        return cv(world).door_fraction[0];
    }
    let doors = all.into_iter().filter(|&e| is_door(world, e)).count();
    tax_rate(cv(world), doors, false)
}

/// port: BuildingPrivlidge.CalculateUpkeepCostFraction
/// inlines: BaseNetworkable.get_isServer
#[crate::probe::hit]
pub fn cost_fraction(world: &World, tc: Entity, doors: bool) -> f32 {
    let rate = if doors {
        door_tax_rate(world, tc)
    } else {
        building_tax_rate(world, tc)
    };
    rate * world
        .get::<Privilege>(tc)
        .map_or(1.0, |p| p.group_multiplier)
}

/// port: BuildingPrivlidge.GetEntityUpkeepMultiplier
#[crate::probe::hit]
fn entity_multiplier(world: &World, tc: Entity, e: Entity, building: f32, door: f32) -> f32 {
    let high_wall = upkeep_of(world, e).is_some_and(|u| u.high_wall);
    if high_wall {
        let group = world
            .get::<Privilege>(tc)
            .map_or(1.0, |p| p.group_multiplier);
        return cv(world).high_wall_upkeep * group;
    }
    if is_door(world, e) { door } else { building }
}

pub(crate) fn upkeep_of(world: &World, e: Entity) -> Option<super::defs::Upkeep> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    world.get_resource::<DecayDefs>()?.get(prefab)?.upkeep
}

/// port: BaseCombatEntity.BuildCost — a block's current grade
/// `CostToBuild()`, else the `repair.itemTarget` blueprint's ingredients and `amountToCreate`.
/// port: BuildingBlock.BuildCost
#[crate::probe::hit]
fn build_cost(world: &World, e: Entity) -> Option<(Amounts, i32)> {
    if let (Some(b), Some(p)) = (world.get::<Block>(e), world.get::<Placed>(e)) {
        let c = &p.construction;
        let g = c.grade(b.grade, b.skin)?;
        let mult = world
            .resource::<ServerConfig>()
            .decay
            .cost_multiplier(g.grade);
        let cost = world.resource::<BuildingDefs>().cost_to_build(
            c,
            g,
            crate::building::defs::grade::NONE,
            mult,
        );
        return Some((cost.iter().map(|c| (c.itemid, c.amount)).collect(), 1));
    }
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let item = world
        .resource::<Prefabs>()
        .get(prefab)?
        .fields
        .repair
        .item
        .clone()?;
    let itemid = world
        .resource::<crate::truth::ItemDefinitions>()
        .by_name(&item)?
        .itemid;
    let bp = world.get_resource::<Blueprints>()?.get(itemid)?;
    let items = bp
        .ingredients()
        .into_iter()
        .map(|(i, a)| (i, a as f32))
        .collect();
    Some((items, bp.amount_to_create))
}

fn add_amount(out: &mut Amounts, itemid: i32, amount: f32) {
    match out.iter_mut().find(|(i, _)| *i == itemid) {
        Some(a) => a.1 += amount,
        None => out.push((itemid, amount)),
    }
}

/// port: DecayEntity.CalculateUpkeepCostAmounts — the `Resources` items of the build cost.
#[crate::probe::hit]
pub fn entity_cost(world: &World, e: Entity, multiplier: f32, out: &mut Amounts) {
    let Some(u) = upkeep_of(world, e) else {
        return;
    };
    let num = u.multiplier * multiplier;
    if num == 0.0 {
        return;
    }
    let Some((items, craft)) = build_cost(world, e) else {
        return;
    };
    let defs = world.resource::<crate::truth::ItemDefinitions>();
    for (itemid, amount) in items {
        if defs.get(itemid).is_none_or(|d| d.category != "Resources") {
            continue;
        }
        add_amount(out, itemid, amount * num / craft.max(1) as f32);
    }
}

/// port: BuildingPrivlidge.CalculateUpkeepCostAmounts — one upkeep period of the whole building.
#[crate::probe::hit]
pub fn cost_amounts(world: &World, tc: Entity) -> Amounts {
    let mut out = Amounts::new();
    let all = members(world, building_id(world, tc));
    let (b, d) = (
        cost_fraction(world, tc, false),
        cost_fraction(world, tc, true),
    );
    for e in all {
        let m = entity_multiplier(world, tc, e, b, d);
        entity_cost(world, e, m, &mut out);
    }
    out
}

fn inventory_amount(world: &World, tc: Entity, itemid: i32) -> i32 {
    world.get::<LootInventory>(tc).map_or(0, |i| {
        i.0.items
            .iter()
            .filter(|it| it.itemid == itemid)
            .map(|it| it.amount)
            .sum()
    })
}

/// port: BuildingPrivlidge.CalculateProtectedMinutes — the scarcest resource's cover (0 when any
/// is missing, or nothing costs upkeep).
#[crate::probe::hit]
pub fn calculate_protected_minutes(world: &World, tc: Entity) -> f32 {
    let period = cv(world).period_minutes();
    let mut best = -1.0f32;
    for (itemid, amount) in cost_amounts(world, tc) {
        let have = inventory_amount(world, tc, itemid);
        if have > 0 && amount > 0.0 {
            let m = have as f32 / amount * period;
            if best == -1.0 || m < best {
                best = m;
            }
        } else {
            best = 0.0;
        }
    }
    if best == -1.0 { 0.0 } else { best }
}

/// port: BuildingPrivlidge.GetProtectedMinutes — recomputed at most once a minute unless forced
/// (or marked dirty by `DelayedUpdate`).
/// inlines: BaseNetworkable.get_isServer
#[crate::probe::hit]
pub fn protected_minutes(world: &mut World, tc: Entity, force: bool) -> f32 {
    let now = crate::sim::realtime(world);
    let Some(p) = world.get::<Privilege>(tc) else {
        return 0.0;
    };
    if !force && now < p.next_protected_calc {
        return p.protected_minutes;
    }
    let m = calculate_protected_minutes(world, tc);
    if let Some(mut p) = world.get_mut::<Privilege>(tc) {
        p.next_protected_calc = now + 60.0;
        p.protected_minutes = m;
    }
    m
}

/// port: BuildingPrivlidge.PurchaseUpkeepTime(DecayEntity, float) — the entity's share of
/// `delta` seconds is owed to the buffer whether or not the inventory covers it; whole items
/// are taken; returns `delta` when it was covered, else 0.
#[crate::probe::hit]
pub fn purchase_upkeep_time(world: &mut World, tc: Entity, e: Entity, delta: f32) -> f32 {
    let (b, d) = (
        cost_fraction(world, tc, false),
        cost_fraction(world, tc, true),
    );
    let period = cv(world).period_minutes() * 60.0;
    let m = entity_multiplier(world, tc, e, b, d) * delta / period;
    let mut cost = Amounts::new();
    entity_cost(world, e, m, &mut cost);
    let affordable = cost
        .iter()
        .all(|&(i, a)| inventory_amount(world, tc, i) as f32 >= a);
    if let Some(mut p) = world.get_mut::<Privilege>(tc) {
        for (i, a) in cost {
            add_amount(&mut p.upkeep_buffer, i, a);
        }
    }
    super::pay::apply_upkeep_payment(world, tc);
    if affordable { delta } else { 0.0 }
}

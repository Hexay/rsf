//! BaseCombatEntity.DoRepair's per-type overrides (vehicles, siege, boats): which entity a hammer
//! hit repairs, the cooldown, `RepairCostFraction`, extra BuildCost and what follows a repair.
//! ConstructableEntity's own DoRepair (build progress): `repair_construct`.

use bevy_ecs::prelude::*;

use crate::building::defs::Cost;
use crate::entity::Networkable;
use crate::truth::Prefabs;
use crate::truth::prefabs::PrefabInfo;

const ENGINE_ON: (&str, &str) = ("error_cannot_repair_with_engine_on", "Cannot repair while the engine is running.");

/// What DoRepair does on an entity before the base body.
pub enum Own {
    Base,
    /// Another entity's DoRepair instead (the hammer's `GetRepairableParent`, a delegating override).
    Redirect(Entity),
    /// `OnRepairFailed` with this phrase.
    Refuse((&'static str, &'static str)),
    /// Nothing happens.
    Skip,
    /// ConstructableEntity's own DoRepair (`repair_construct`).
    Construct,
}

fn prefab(world: &World, e: Entity) -> Option<&PrefabInfo> {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
}

fn parent_is(world: &World, e: Entity, type_name: &str) -> Option<Entity> {
    crate::children::parent_of(world, e).filter(|&p| p != e && prefab(world, p).is_some_and(|i| i.is(type_name)))
}

/// port: Hammer.DoAttackShared's ShouldRepairViaParent (BoatBuildingBlock: its PlayerBoat while
/// `HammerRepairEnabled`, default on), BallistaGun.DoRepair (a parented gun repairs its
/// Ballista), HotAirBalloonEquipment.DoRepair (its balloon), PlayerHelicopter.DoRepair (not
/// with the engine on), ConstructableEntity (its own; subclasses skipped: not ported).
#[crate::probe::hit]
pub fn dispatch(world: &World, e: Entity, info: &PrefabInfo) -> Own {
    let parent = |t| parent_is(world, e, t).map_or(Own::Base, Own::Redirect);
    if info.is("BoatBuildingBlock") {
        parent("PlayerBoat")
    } else if info.is("BallistaGun") {
        parent("Ballista")
    } else if info.is("HotAirBalloonEquipment") {
        parent_is(world, e, "HotAirBalloon").map_or(Own::Skip, Own::Redirect)
    } else if info.is("PlayerHelicopter") && crate::base::flags::has(world, e, crate::base::flags::ON) {
        Own::Refuse(ENGINE_ON)
    } else if info.type_name == "ConstructableEntity" {
        Own::Construct
    } else if info.is("ConstructableEntity") {
        Own::Skip
    } else {
        Own::Base
    }
}

/// port: BaseCombatEntity.GetDamageRepairCooldown (30; BatteringRamHead 0). TODO: ConstructableEntity's 5.
#[crate::probe::hit]
pub fn cooldown(world: &World, e: Entity) -> f32 {
    if crate::deployable::ctx::is(world, e, "BatteringRamHead") { 0.0 } else { 30.0 }
}

/// port: BaseCombatEntity.RepairCostFraction (0.5; PlayerBoat 1) for a non-BuildingBlock.
#[crate::probe::hit]
pub fn cost_fraction(info: &PrefabInfo) -> f32 {
    if info.is("PlayerBoat") { 1.0 } else { 0.5 }
}

/// port: HotAirBalloon.BuildCost's tail — each equipment child's own BuildCost (after the base's).
#[crate::probe::hit]
pub fn balloon_equipment_cost(world: &mut World, e: Entity) -> Vec<Cost> {
    let kids = crate::children::children_of(world, e);
    let mut out = Vec::new();
    for k in kids {
        let Some(r) = prefab(world, k).filter(|i| i.is("HotAirBalloonEquipment")).map(|i| i.fields.repair.clone()) else { continue };
        out.extend(super::repair::item_build_cost(world, &r).unwrap_or_default());
    }
    out
}

/// port: TrainCar.DoRepair's tail — a dead car with health again is alive (its ActualDeath
/// invoke is not modelled here).
#[crate::probe::hit]
pub fn train_car_revive(world: &mut World, e: Entity) {
    if crate::combat::state::health(world, e) <= 0.0 {
        return;
    }
    if let Some(mut c) = world.get_mut::<crate::combat::hurt::Combat>(e) {
        c.dead = false;
    }
}

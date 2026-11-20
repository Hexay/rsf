//! Restored entities' decay on vanilla's recorded runs (tools/replay decay_ticks.rs): their
//! `lastDecayTick`, `DecayTick` invoke phases and placement-window closes are not saved.
//! `DecayEntity.OnDecay` (`privilege::decay`), `ModularCar.DecayTick`, `BaseSiegeWeapon.DecayTick`
//! (`vehicle::siege_tower`), `HotAirBalloon.DecayTick` and, without ClockTap's, `RidableHorse.HorseDecay`
//! (a run is recorded only past their gates, with `IsOutside`'s result), and the
//! `StopBeingDemolishable` / `StopBeingRotatable` invokes.

use bevy_ecs::prelude::*;

use super::entity;
use super::pins::{ClockPins, Now, due};
use crate::building::block::{flags, set_flag};
use crate::entity::Networkable;
use crate::entity::saved::Restored;
use crate::persist::save_list::SaveList;
use crate::privilege::decay::{hurt_decay, recorded_on_decay};
use crate::truth::Prefabs;

/// `modularcar.outsidedecayminutes`.
const CAR_DECAY_MINUTES: f32 = 864.0;
/// `hotairballoon.outsidedecayminutes`.
const BALLOON_DECAY_MINUTES: f32 = 180.0;

fn restored(world: &World, id: u64) -> Option<Entity> {
    entity(world, id).filter(|&e| world.get::<Restored>(e).is_some())
}

pub fn run(world: &mut World, c: &mut ClockPins, now: Now) {
    for (_, id, tick) in due(&mut c.entity_decay, now) {
        if let (Some(e), Some(dt)) = (restored(world, id), tick.dt()) {
            recorded_on_decay(world, e, dt, tick.var.map(f32::from_bits));
        }
    }
    for (_, id, tick) in due(&mut c.vehicle_decay, now) {
        match restored(world, id) {
            Some(e) => vehicle_decay(world, e, tick.has(1)),
            None if super::horse::decay_recorded(world, id, tick.has(1)) => {}
            None => balloon_decay(world, id, tick.has(1)),
        }
    }
    for (kinds, flag) in [(&mut c.demolish_stop, flags::DEMOLISH), (&mut c.rotate_stop, flags::CAN_ROTATE)] {
        for (_, id, _) in due(kinds, now) {
            if let Some(e) = restored(world, id) {
                set_flag(world, e, flag, false);
            }
        }
    }
}

fn vehicle_decay(world: &mut World, e: Entity, outside: bool) {
    let Some(info) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else {
        return;
    };
    if info.is("ModularCar") {
        car_decay(world, e, outside);
    } else if info.is("BaseSiegeWeapon") {
        let max = max_health(world, e);
        crate::vehicle::siege_tower::decay_tick(world, e, outside, max);
    } else if info.is("Bike") {
        if outside {
            self_decay(world, e, 1.0 / BIKE_DECAY_MINUTES);
        }
    } else if info.is("PlayerHelicopter") {
        self_decay(world, e, 1.0 / if outside { HELI_OUTSIDE_MINUTES } else { HELI_INSIDE_MINUTES });
    } else if info.is("MotorRowboat") || info.is("BaseSubmarine") {
        water_vehicle_decay(world, e, outside);
    }
}

/// `bike.outsidedecayminutes`; `minicopter`/`PlayerHelicopter` `outsidedecayminutes`,
/// `insidedecayminutes`; `motorrowboat` (and `basesubmarine`) `outsidedecayminutes`,
/// `deepwaterdecayminutes`.
const BIKE_DECAY_MINUTES: f32 = 1440.0;
const HELI_OUTSIDE_MINUTES: f32 = 480.0;
const HELI_INSIDE_MINUTES: f32 = 2880.0;
const BOAT_OUTSIDE_MINUTES: f32 = 180.0;
const BOAT_DEEP_MINUTES: f32 = 120.0;
/// `WaterVehicleDecay`'s `decayTickRate` (both callers pass 60).
const BOAT_DECAY_TICK: f32 = 60.0;

/// port: Bike.BikeDecay past their gates: `Hurt(MaxHealth × frac,
/// Decay, this, useProtection: false)`.
/// port: PlayerHelicopter.DecayTick
#[crate::probe::hit]
fn self_decay(world: &mut World, e: Entity, frac: f32) {
    let amount = max_health(world, e) * frac;
    hurt_decay(world, e, amount, Some(e), false);
}

/// port: BaseBoat.WaterVehicleDecay past its gate (60 s ticks; MotorRowboat.BoatDecay,
/// BaseSubmarine.SubmarineDecay): `IsOutside` (recorded) or never, and past 12 m of water the deep
/// rate. Depth = ocean over terrain where `GetWaterInfo` is valid (no waves, rivers or lakes).
#[crate::probe::hit]
pub(crate) fn water_vehicle_decay(world: &mut World, e: Entity, outside: bool) {
    let mut minutes = if outside { BOAT_OUTSIDE_MINUTES } else { f32::INFINITY };
    let p = crate::entity::bounds::position(world, e).unwrap_or_default();
    let depth = if crate::liquid::water::test(world, p) { (-world.resource::<crate::world::WorldInfo>().height.height(p.x, p.z)).max(0.0) } else { 0.0 };
    if depth > 12.0 {
        let t = ((depth - 12.0) / 4.0).clamp(0.0, 1.0);
        minutes = minutes.min(BOAT_DEEP_MINUTES / (0.1 + 0.9 * t));
    }
    if minutes.is_finite() {
        self_decay(world, e, BOAT_DECAY_TICK / 60.0 / minutes);
    }
}

/// The saved `maxHealthOverride` (0: none).
pub(crate) fn max_health_override(world: &World, e: Entity) -> f32 {
    world.get::<Restored>(e).and_then(|r| r.0.base_combat.as_deref()).map_or(0.0, |c| c.max_health_override)
}

/// `maxHealthOverride`, else a balloon's equipment-set `_maxHealth`, else a module's item
/// condition (`BaseVehicleModule.MaxHealth`), else the prefab's health.
pub(crate) fn max_health(world: &World, e: Entity) -> f32 {
    let over = max_health_override(world, e);
    if over > 0.0 {
        return over;
    }
    if let Some(m) = crate::vehicle::balloon_equip::max_health(world, e) {
        return m;
    }
    let Some(info) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else {
        return 0.0;
    };
    if (info.is("BaseVehicleModule") || info.is("ModularCar"))
        && let Some(item) = info.fields.repair.item.as_deref()
        && let Some(max) = world.resource::<crate::truth::ItemDefinitions>().by_name(item.strip_prefix("item:").unwrap_or(item)).map(|d| d.condition_max).filter(|&m| m > 0.0)
    {
        return max;
    }
    info.start_health.unwrap_or(0.0)
}

/// `AttachedModuleEntities`, in net id order.
fn modules(world: &mut World, car: Entity) -> Vec<Entity> {
    let mut v: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &Networkable), With<Restored>>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    v.sort_unstable();
    v.into_iter()
        .map(|(_, e)| e)
        .filter(|&m| crate::children::parent_of(world, m) == Some(car))
        .filter(|&m| {
            let prefab = world.get::<Networkable>(m).map_or(0, |n| n.prefab_id);
            world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("BaseVehicleModule"))
        })
        .collect()
}

/// port: ModularCar.DecayTick past its gate (not destroyed, on, immune, dead or within 10 min of
/// the engine running) → `DoDecayDamage`: every module takes the largest module's share.
#[crate::probe::hit]
fn car_decay(world: &mut World, e: Entity, outside: bool) {
    let mut num = 1.0 / CAR_DECAY_MINUTES;
    if !outside {
        num *= 0.1;
    }
    let modules = modules(world, e);
    let max = if modules.is_empty() { max_health(world, e) } else { modules.iter().map(|&m| max_health(world, m)).fold(f32::MIN, f32::max) };
    let damage = max * num;
    for m in &modules {
        hurt_decay(world, *m, damage, None, true);
    }
    if modules.is_empty() {
        hurt_decay(world, e, damage, None, true);
    }
}

/// port: HotAirBalloon.DecayTick past its gate (alive, not blasted for 600 s, not a fully
/// inflated balloon that moved): `Hurt(MaxHealth / outsidedecayminutes)` outside or inflated,
/// without protection. Balloons are not run (`entity::saved` DEFERRED): it lands on the dormant
/// record as `health -= amount` (a death is not modelled).
#[crate::probe::hit]
fn balloon_decay(world: &mut World, uid: u64, outside: bool) {
    let Some(rec) = world.get_resource_mut::<SaveList>().and_then(|mut l| l.dormant_mut(uid).cloned()) else {
        return;
    };
    let prefab = rec.base_networkable.as_deref().map_or(0, |n| n.prefab_id);
    let inflated = rec.hot_air_balloon.as_deref().is_some_and(|b| b.inflation_amount >= 1.0);
    let Some(c) = rec.base_combat.as_deref() else { return };
    if !(outside || inflated) {
        return;
    }
    let start = world.resource::<Prefabs>().get(prefab).filter(|p| p.is("HotAirBalloon")).and_then(|p| p.start_health);
    let Some(max) = (if c.max_health_override > 0.0 { Some(c.max_health_override) } else { start }) else { return };
    let num = 1.0 / BALLOON_DECAY_MINUTES;
    if let Some(mut list) = world.get_resource_mut::<SaveList>()
        && let Some(bc) = list.dormant_mut(uid).and_then(|r| r.base_combat.as_deref_mut())
    {
        bc.health = (c.health - max * num).max(0.0);
    }
}

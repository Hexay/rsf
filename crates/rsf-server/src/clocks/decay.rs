//! Restored entities' decay on vanilla's recorded runs (tools/replay decay_ticks.rs): their
//! `lastDecayTick`, `DecayTick` invoke phases and placement-window closes are not saved.
//! `DecayEntity.OnDecay` (`privilege::decay`), `ModularCar.DecayTick`, `BaseSiegeWeapon.DecayTick`
//! (`vehicle::siege_tower`), `HotAirBalloon.DecayTick` and, without ClockTap's, `RidableHorse.HorseDecay`
//! (a run is recorded only past their gates, with `IsOutside`'s result), and the
//! `StopBeingDemolishable` / `StopBeingRotatable` invokes.

use bevy_ecs::prelude::*;

use super::entity;
use super::pins::{ClockPins, Now, due};
use crate::building::block::{flags, stop_flag};
use crate::entity::Networkable;
use crate::entity::saved::Restored;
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
        if super::horse::decay_recorded(world, id, tick.has(1)) || balloon_decay(world, id, tick.has(1)) {
            continue;
        }
        if let Some(e) = restored(world, id) {
            vehicle_decay(world, e, tick.has(1));
        }
    }
    for (kinds, flag) in [(&mut c.demolish_stop, flags::DEMOLISH), (&mut c.rotate_stop, flags::CAN_ROTATE)] {
        for (_, id, _) in due(kinds, now) {
            if let Some(e) = restored(world, id) {
                stop_flag(world, e, flag);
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
    } else if info.is("MotorRowboat") {
        if !crate::base::flags::has(world, e, crate::base::flags::BROKEN) {
            let m = boat_minutes(world, "motorrowboat");
            water_decay_past_gate(world, e, BOAT_DECAY_TICK, m.outside, m.deep, !outside);
        }
    } else if info.is("BaseSubmarine") {
        let m = boat_minutes(world, "basesubmarine");
        water_decay_past_gate(world, e, BOAT_DECAY_TICK, m.outside, m.deep, !outside);
    }
}

/// `bike.outsidedecayminutes`; `minicopter`/`PlayerHelicopter` `outsidedecayminutes`,
/// `insidedecayminutes`.
const BIKE_DECAY_MINUTES: f32 = 1440.0;
const HELI_OUTSIDE_MINUTES: f32 = 480.0;
const HELI_INSIDE_MINUTES: f32 = 2880.0;
/// `WaterVehicleDecay`'s `decayTickRate` (every caller passes 60).
pub(crate) const BOAT_DECAY_TICK: f32 = 60.0;

/// A boat class's decay `[ServerVar]`s (`<class>.outsidedecayminutes`, `deepwaterdecayminutes`,
/// `decaystartdelayminutes`), at their defaults when unset.
pub(crate) struct BoatMinutes {
    pub outside: f32,
    pub deep: f32,
    pub start_delay: f32,
}

pub(crate) fn boat_minutes(world: &World, class: &str) -> BoatMinutes {
    let var = |name: &str, def| crate::conn::convars::float(world, &format!("{class}.{name}"), def);
    BoatMinutes { outside: var("outsidedecayminutes", 180.0), deep: var("deepwaterdecayminutes", 120.0), start_delay: var("decaystartdelayminutes", 45.0) }
}

/// port: Bike.BikeDecay past their gates: `Hurt(MaxHealth × frac,
/// Decay, this, useProtection: false)`.
/// port: PlayerHelicopter.DecayTick
#[crate::probe::hit]
fn self_decay(world: &mut World, e: Entity, frac: f32) {
    let amount = max_health(world, e) * frac;
    hurt_decay(world, e, amount, Some(e), false);
}

/// port: BaseBoat.WaterVehicleDecay(BaseCombatEntity,Single,Single,Single,Single,Single,Boolean)
#[crate::probe::port(ent = None, user = None)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn water_vehicle_decay(
    world: &mut World,
    entity: Entity,
    decay_tick_rate: f32,
    time_since_last_used: f32,
    outside_decay_minutes: f32,
    deep_water_decay_minutes: f32,
    decay_start_delay_minutes: f32,
    prevent_decay_indoors: bool,
) {
    if crate::combat::health_port::health_fraction(world, entity) == 0.0 || time_since_last_used < 60.0 * decay_start_delay_minutes {
        return;
    }
    let indoors = prevent_decay_indoors && !crate::privilege::outside::is_outside(world, entity);
    water_decay_past_gate(world, entity, decay_tick_rate, outside_decay_minutes, deep_water_decay_minutes, indoors);
}

/// WaterVehicleDecay past its gate (a replay's recorded run passes the recorded `IsOutside`):
/// none indoors, and past 12 m of water the deep rate. Depth = ocean over terrain where
/// `GetWaterInfo` is valid (no waves, rivers or lakes).
fn water_decay_past_gate(world: &mut World, e: Entity, decay_tick_rate: f32, outside_minutes: f32, deep_minutes: f32, indoors: bool) {
    use crate::math::mathf::{inverse_lerp_exact, lerp_exact, min};
    let p = crate::entity::bounds::position(world, e).unwrap_or_default();
    let depth = if crate::liquid::water::test(world, p) { (-world.resource::<crate::world::WorldInfo>().height.height(p.x, p.z)).max(0.0) } else { 0.0 };
    let mut minutes = if indoors { f32::INFINITY } else { outside_minutes };
    if depth > 12.0 {
        let t = inverse_lerp_exact(12.0, 16.0, depth);
        minutes = min(minutes, deep_minutes / lerp_exact(0.1, 1.0, t));
    }
    if minutes != f32::INFINITY {
        self_decay(world, e, decay_tick_rate / 60.0 / minutes);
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
/// without protection, on the restored balloon or a dormant record (`horse::Target`). False: not a
/// balloon.
#[crate::probe::hit]
fn balloon_decay(world: &mut World, uid: u64, outside: bool) -> bool {
    let Some((target, rec)) = super::horse::record(world, uid) else { return false };
    let prefab = rec.base_networkable.as_deref().map_or(0, |n| n.prefab_id);
    let Some(start) = world.resource::<Prefabs>().get(prefab).filter(|p| p.is("HotAirBalloon")).map(|p| p.start_health) else {
        return false;
    };
    let inflated = rec.hot_air_balloon.as_deref().is_some_and(|b| b.inflation_amount >= 1.0);
    let Some(c) = rec.base_combat.as_deref() else { return true };
    if !(outside || inflated) {
        return true;
    }
    let Some(max) = (if c.max_health_override > 0.0 { Some(c.max_health_override) } else { start }) else { return true };
    super::horse::hurt_target(world, target, c.health, max * (1.0 / BALLOON_DECAY_MINUTES));
    true
}

//! `BaseMetabolism.ServerUpdate` → `PlayerMetabolism.RunMetabolism` + `DoMetabolismDamage`, then
//! `SendChanges`, from the per-player update (`BasePlayer.ConnectedPlayersUpdate`).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::Vec3 as PVec3;

use super::{Metabolism, player_core};
use super::environment::{clothing, current_comfort, late_temperature, water_factor};
use super::send::send_changes;
use crate::combat::convars::METABOLISM_TICK;
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::seconds_since_attacked;
use crate::combat::state::state;
use crate::entity::player::{Player, flags, life};
use crate::entity::{NetworkDirty, Transform, estimated};
use crate::math::mathf::{inverse_lerp, inverse_lerp_exact, lerp};

/// `Rust.DamageType` values only the metabolism deals.
const COLD: usize = 3;
const DROWNED: usize = 4;
const RADIATION: usize = 13;

/// `BasePlayer.PlayerFlags.NoSprint`.
const NO_SPRINT: i32 = 0x2000;

/// port: BasePlayer.ConnectedPlayersUpdate.UpdateMetabolism — `metabolism.ServerUpdate(
/// Player.serverTickInterval)` of the players `entity::admission` admitted this frame, alive and in
/// game. Gotcha: a player is admitted only every second interval (GatherPlayersToUpdate advances
/// `lastPlayerTick` past now, then waits a full interval more), so it runs at 8 Hz, at the
/// player's own phase, while adding 1/16 s: a metabolism tick every 2.125 s of 1.0625 s (corpus
/// 2026-10-19/24 `UpdateMetabolism` cadence). A replay ticks where vanilla did (`super::pins`).
#[crate::probe::hit]
pub fn update_metabolism(world: &mut World, players: &[Entity]) {
    let dt = crate::config::ServerConfig::network_period(world.resource()).as_secs_f32();
    for &e in players {
        let updated = world.get::<Player>(e).is_some_and(|p| {
            p.lifestate == life::ALIVE && !p.has(flags::RECEIVING_SNAPSHOT) && p.owner.is_some()
        });
        if !updated {
            continue;
        }
        let upto = super::get_mut(world, e).pinned_upto;
        let pinned = super::pins::pinned_tick(world, e, dt, upto);
        let at = (crate::populate::pinned::clock(world).unwrap_or(f64::INFINITY), super::tod::late_hour(world));
        let mut m = super::get_mut(world, e);
        m.since_tick += dt;
        let due = match pinned {
            Some(tick) => tick.and_then(|(t, delta)| {
                m.pinned_upto = t;
                super::pins::defer(&mut m, t, delta, at)
            }),
            None => (m.since_tick > METABOLISM_TICK).then_some(m.since_tick),
        };
        let ran = due.is_some();
        if let Some(delta) = due {
            m.since_tick = 0.0;
            run_tick(world, e, delta);
        }
        let pending = world
            .get::<Metabolism>(e)
            // a tick waiting for its stamp is this update's: it sends them
            .is_some_and(|m| (m.dirty || m.needs_full_snapshot) && m.deferred.is_none());
        let connected = world.get::<Player>(e).is_some_and(|p| p.owner.is_some());
        if (ran || pending) && connected {
            send_changes(world, e);
        }
    }
}

/// BaseMetabolism.ServerUpdate's due half: RunMetabolism + DoMetabolismDamage when alive.
pub(super) fn run_tick(world: &mut World, e: Entity, delta: f32) {
    if world.get::<Player>(e).is_some_and(|p| p.lifestate == life::ALIVE) {
        run_metabolism(world, e, delta);
        do_metabolism_damage(world, e, delta);
    }
}

pub(super) fn health(world: &World, e: Entity) -> f32 {
    world.get::<Player>(e).map_or(0.0, |p| p.health)
}

/// port: BasePlayer.Heal — a crawler books what it healed; the health
/// setter, then `SendNetworkUpdate`.
/// port: BaseCombatEntity.Heal
#[crate::probe::port(this = e)]
pub fn heal(world: &mut World, e: Entity, amount: f32) {
    let before = crate::combat::state::health(world, e);
    crate::combat::health_port::set_health(world, e, before + amount);
    if crate::combat::wounded::is_crawling(world, e) {
        let healed = health(world, e) - before;
        state(world, e).wounding.healing_while_crawling += healed;
    }
    world.entity_mut(e).insert(NetworkDirty);
    crate::entity::rust_log::log_entry(world, e, crate::entity::rust_log::EntryType::Combat, 2, &|| format!("healed {amount}"));
}

fn speeds(world: &World, e: Entity) -> (f32, f32) {
    (estimated::get(world, e).speed, estimated::speed_2d(world, e))
}

fn set_no_sprint(world: &mut World, e: Entity, on: bool) {
    if let Some(mut p) = world.get_mut::<Player>(e)
        && p.has(NO_SPRINT) != on
    {
        p.set(NO_SPRINT, on);
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: PlayerMetabolism.RunMetabolism — no game modes, tutorial, rain or snow; water
/// is `environment::water_factor`'s.
#[crate::probe::hit]
fn run_metabolism(world: &mut World, e: Entity, delta: f32) {
    if crate::plugins::world_hooks::run_player_metabolism(world, e, delta) {
        return;
    }
    player_core::refresh_calorie_capacity(world, e);
    if world.get::<Player>(e).is_none_or(|p| p.owner.is_none()) {
        return super::recovery::move_oxygen(world, e, delta);
    }
    let god = crate::entity::player::is_god(world, e);
    let env = late_temperature(world, e);
    let mut comfort_target = current_comfort(world, e);
    crate::emit::live::player::update_workbench_flags(world, e);
    let in_zone = crate::entity::player_flags::in_safe_zone(world, e);
    crate::entity::sash::set_player_flag(world, e, crate::entity::player_flags::pf::SAFE_ZONE, in_zone);
    let (cold, waterproof) = clothing(world, e);
    let since_attacked = seconds_since_attacked(world, e);
    let (speed, speed_2d) = speeds(world, e);
    let max_speed = crate::entity::player_move::get_max_speed(world, e);
    let max_health = crate::combat::max_health::max_health(world, e);
    let health_fraction = health(world, e) / max_health;
    let water = water_factor(world, e);
    let adjustment = player_core::get_core_temp_adjustment(world, e);
    let core_limits = world
        .get::<Metabolism>(e)
        .map(|m| (player_core::get_core_temp_min(world, e, m), player_core::get_core_temp_max(world, e, m)));
    let mut m = super::get_mut(world, e);
    let (core_min, core_max) = core_limits.unwrap_or((m.temperature.min, m.temperature.max));
    let core = env + adjustment - m.wetness.value * 34.0;
    let insulation = (cold * 1.5).mono_clamp(-1.0, 1.0);
    let chill = inverse_lerp(20.0, -50.0, env);
    let warmth = inverse_lerp(20.0, 30.0, env);
    let target = (core
        + chill * 70.0 * insulation
        + warmth * 10.0 * insulation.abs()
        + m.heartrate.value * 5.0)
        .mono_clamp(core_min, core_max);
    m.temperature.move_towards(target, delta * 5.0);
    if m.temperature.value >= 40.0 {
        comfort_target = 0.0;
    }
    m.comfort.move_towards(comfort_target, delta / 5.0);
    let regen_below = 0.6 + 0.4 * m.comfort.value;
    let mut healed = 0.0;
    if m.calories.value > 100.0
        && health_fraction < regen_below
        && m.radiation_poison.fraction() < 0.25
        && since_attacked > 10.0
        && !m.significant_bleeding()
        && m.temperature.value >= 10.0
        && m.hydration.value > 40.0
    {
        // f64 intermediates narrowed at each store: Mono's evaluation, see rsf_unity::wide
        let w = f64::from;
        let fed = inverse_lerp_exact(m.calories.min, m.calories.max, m.calories.value);
        let mut cost = (5.0 * w(max_health) * w(0.8f32) / 600.0) as f32;
        cost = (w(cost) + w(cost) * w(fed) * 0.5) as f32;
        let mut rate = cost / 5.0;
        rate = (w(rate) + w(rate) * w(m.comfort.value) * 6.0) as f32;
        healed = rate * delta;
        m.calories.subtract(cost * delta);
        m.hydration.subtract((w(cost) * w(delta) * w(0.2f32)) as f32);
    }
    let effort = speed_2d / max_speed * 0.75;
    m.heartrate
        .move_towards((0.05 + effort).mono_clamp(0.0, 1.0), delta * 0.1);
    if !god {
        let burn = m.heartrate.fraction() * 0.375;
        m.calories.move_towards(0.0, delta * burn);
        let thirst = 1.0 / 120.0
            + inverse_lerp(40.0, 60.0, m.temperature.value) * (1.0 / 12.0)
            + m.heartrate.value * (1.0 / 15.0);
        m.hydration.move_towards(0.0, delta * thirst);
    }
    let no_sprint = m.hydration.fraction() <= 0.0 || m.radiation_poison.value >= 100.0;
    if m.temperature.value > 40.0 {
        let t = m.temperature.value;
        m.hydration.add(-(inverse_lerp(40.0, 200.0, t) * delta));
    }
    if m.temperature.value < 10.0 {
        let shiver = inverse_lerp(20.0, -100.0, m.temperature.value);
        m.heartrate
            .move_towards(lerp(0.2, 1.0, shiver), delta * 2.0 * shiver);
    }
    if !waterproof && water > 0.0 {
        m.wetness.value = m.wetness.value.max(water.mono_clamp(m.wetness.min, m.wetness.max));
    }
    let wet_target = m.wetness.value.max(0.0);
    let wet_target = if waterproof { 0.0 } else { wet_target };
    m.wetness.move_towards(wet_target, delta * 0.05);
    if water < m.wetness.value {
        m.wetness
            .move_towards(0.0, delta * 0.2 * inverse_lerp(0.0, 100.0, env));
    }
    m.poison.move_towards(0.0, delta * (5.0 / 9.0));
    if m.wetness.fraction() > 0.4 && speed > 0.25 && m.radiation_level.fraction() == 0.0 {
        let rp = m.radiation_poison.value;
        let wf = m.wetness.fraction();
        m.radiation_poison.subtract(rp * 0.2 * wf * delta * 0.2);
    }
    if healed != 0.0 {
        heal(world, e, healed);
    }
    set_no_sprint(world, e, no_sprint);
    super::recovery::run_radiation_and_recovery(world, e, delta, god);
}

/// `ownerEntity.Hurt(amount, type, null, useProtection)` → BasePlayer.Hurt.
fn hurt(world: &mut World, e: Entity, kind: usize, amount: f32, use_protection: bool) {
    let at: PVec3 = world
        .get::<Transform>(e)
        .map_or(PVec3::ZERO, |t| t.position.into());
    tracing::debug!("metabolism hurt {:?}: type {kind} {amount}", world.get::<crate::entity::Networkable>(e).map(|n| n.id.0));
    let mut hit = HitInfo::new_damage(None, e, kind, amount, at, PVec3::ZERO);
    hit.use_protection = use_protection;
    crate::combat::player::hurt(world, e, &mut hit);
}

pub(super) fn value(world: &World, e: Entity, f: impl Fn(&Metabolism) -> f32) -> f32 {
    world.get::<Metabolism>(e).map_or(0.0, f)
}

/// port: PlayerMetabolism.DoMetabolismDamage — hunger,
/// thirst, cold, heat, bleeding, poison and radiation while connected (a god skips bleeding and
/// poison; the rest it is immortal to); drowning always.
/// port: BaseMetabolism.DoMetabolismDamage
#[crate::probe::hit]
fn do_metabolism_damage(world: &mut World, e: Entity, delta: f32) {
    let connected = world.get::<Player>(e).is_some_and(|p| p.owner.is_some());
    let god = crate::entity::player::is_god(world, e);
    if connected {
        let calories = value(world, e, |m| m.calories.value);
        if calories <= 20.0 {
            let a = inverse_lerp(20.0, 0.0, calories) * delta * (1.0 / 12.0);
            hurt(world, e, damage::HUNGER, a, true);
        }
        let hydration = value(world, e, |m| m.hydration.value);
        if hydration <= 20.0 {
            let a = inverse_lerp(20.0, 0.0, hydration) * delta * (2.0 / 15.0);
            hurt(world, e, damage::THIRST, a, true);
        }
        let t = value(world, e, |m| m.temperature.value);
        let cold = inverse_lerp(1.0, -50.0, t) * delta;
        if t < -20.0 {
            hurt(world, e, COLD, cold, true);
        } else if t < -10.0 {
            hurt(world, e, COLD, cold * 0.3, true);
        } else if t < 1.0 {
            hurt(world, e, COLD, cold * 0.1, true);
        }
        if t > 60.0 {
            hurt(world, e, damage::HEAT, inverse_lerp(60.0, 200.0, t) * delta * 5.0, true);
        }
        if !god && value(world, e, |m| m.bleeding.value) > 0.0 {
            let a = delta * (1.0 / 3.0);
            hurt(world, e, damage::BLEEDING, a, true);
            super::get_mut(world, e).bleeding.subtract(a);
        }
        let poison = value(world, e, |m| m.poison.value);
        if !god && poison > 0.0 {
            hurt(world, e, damage::POISON, poison * delta * 0.1, true);
        }
        let rads = value(world, e, |m| m.radiation_poison.value);
        if rads > 0.0 {
            let a = (1.0 + (rads / 25.0).mono_clamp(0.0, 1.0) * 5.0) * (delta / 5.0);
            hurt(world, e, RADIATION, a, true);
            super::get_mut(world, e).radiation_poison.subtract(a);
        }
    }
    let oxygen = value(world, e, |m| m.oxygen.value);
    if oxygen < 0.5 {
        let scale = if connected { 1.0 } else { 0.01 };
        let a = inverse_lerp(0.5, 0.0, oxygen) * delta * 20.0 * scale;
        hurt(world, e, DROWNED, a, false);
    }
}

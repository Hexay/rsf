//! `FarmableAnimal` needs: `TickHappiness` (hunger, thirst, love, sunlight; sleeping; eating and
//! drinking from the coop; eggs; heal/hurt), queued by a 1 s repeat from 10 s after
//! `ServerInit`. Movement (`MoveToNewLocation`) is not ported. A restored chicken's invoke phase
//! and timers (`lastEat`, `nextEggProduction`, …) are not saved: they start as on a server load
//! (a replay pins the phase: `super::pins`).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_ai::math::remap_clamped;

use super::{Timer, timer};
use crate::base::flags::{RESERVED2, RESERVED3};
use crate::deployable::ctx;
use crate::entity::saved::Restored;

const MAX_STAT: f32 = 100.0;
const FOOD_SLOT: i32 = 1;
const WATER_SLOT: i32 = 2;

/// The animal's stats and its `TimeSince` / `TimeUntil` clocks (as `Time.time` stamps).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Happiness {
    pub hunger: f32,
    pub thirst: f32,
    pub love: f32,
    pub sunlight: f32,
    last_tick: f32,
    last_eat: f32,
    last_drink: f32,
    next_egg: f32,
    next_health: f32,
    woken_up: f32,
}

impl Happiness {
    fn with_stats([hunger, thirst, love, sunlight]: [f32; 4]) -> Self {
        Self { hunger, thirst, love, sunlight, last_tick: 0.0, last_eat: 0.0, last_drink: 0.0, next_egg: 0.0, next_health: 0.0, woken_up: 0.0 }
    }

    /// `HappinessNormalised`.
    fn normalised(&self) -> f32 {
        ((w(self.hunger) + w(self.thirst) + w(self.love) + w(self.sunlight)) / 4.0 / 100.0) as f32
    }
}

/// The prefab's `FarmableAnimal` fields (C# initialisers when absent).
struct Fields {
    hunger: f32,
    thirst: f32,
    love: f32,
    sun_down: f32,
    sun_up: f32,
    eat_every: f32,
    per_food: f32,
    drink_every: f32,
    per_drink: f32,
    health_every: f32,
    health_scale: f32,
    egg_min: f32,
    egg_max: f32,
    reposition: (f32, f32),
    egg_item: Option<String>,
}

fn fields(world: &World, e: Entity) -> Fields {
    let io = ctx::prefab(world, e).and_then(|p| p.io.clone());
    let f = |k: &str, d: f32| io.as_ref().and_then(|m| m.get(k)?.as_f64()).map_or(d, |x| x as f32);
    Fields {
        hunger: f("HungerDecayRate", 0.5),
        thirst: f("ThirstDecayRate", 0.1),
        love: f("LoveDecayRate", 0.1),
        sun_down: f("SunlightDecayRate", 0.05),
        sun_up: f("SunlightIncreaseRate", 0.05),
        eat_every: f("MinimumTimeBetweenEating", 30.0),
        per_food: f("AmountPerFood", 0.4),
        drink_every: f("MinimumTimeBetweenDrinking", 10.0),
        per_drink: f("AmountPerDrink", 0.1),
        health_every: f("HealthChangeRate", 10.0),
        health_scale: f("HealthChangeScale", 1.0),
        egg_min: f("MinimumMinutesBetweenProduction", 10.0),
        egg_max: f("MaximumMinutesBetweenProduction", 50.0),
        reposition: (f("RepositionMinTime", 10.0), f("RepositionMaxTime", 30.0)),
        egg_item: io.as_ref().and_then(|m| m.get("ItemToCreate")?.as_str()?.strip_prefix("item:").map(str::to_owned)),
    }
}

/// port: FarmableAnimal.ServerInit — the reposition and egg draws (unpinned: a restored
/// chicken's were made before the window), `lastHappinessTick = 0`, the 1 s repeat from 10 s.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "FarmableAnimal") {
        return;
    }
    const SITE: &str = "FarmableAnimal.ServerInit";
    let f = fields(world, e);
    crate::rand::unpinned_range(world, SITE, f.reposition.0, f.reposition.1);
    let egg = (w(crate::rand::unpinned_range(world, SITE, f.egg_min, f.egg_max)) * 60.0) as f32;
    let saved = world.get::<Restored>(e).and_then(|r| r.0.farmable_animal.as_ref()).map(|s| [s.hunger, s.thirst, s.love, s.sunlight]);
    let started = world.get::<Happiness>(e).map(|h| [h.hunger, h.thirst, h.love, h.sunlight]);
    let now = ctx::now(world);
    let stats = saved.or(started).unwrap_or([MAX_STAT; 4]);
    world.entity_mut(e).insert(Happiness { last_tick: now, next_egg: until(now, egg), ..Happiness::with_stats(stats) });
    ctx::invoke(world, e, timer(Timer::HappinessTick), 10.0);
}

/// port: FarmableAnimal.ApplyStartingStats — the stats, before `Spawn`; the caller sets the name.
#[crate::probe::hit]
pub(super) fn apply_starting_stats(world: &mut World, e: Entity, site: &str) {
    let stats = std::array::from_fn(|_| crate::rand::unpinned_range(world, site, 20.0, 40.0));
    world.entity_mut(e).insert(Happiness::with_stats(stats));
}

/// The restored animals with recorded snapshots (`super::pins`), with hunger's decay per second.
pub(super) fn restored(world: &mut World) -> Vec<(Entity, Vec<[f64; 6]>, f64)> {
    let es = crate::entity::net_cached::with_query::<Entity, (With<Happiness>, With<Restored>), _>(world, |q, w| q.iter(w).collect::<Vec<_>>());
    es.into_iter().filter_map(|e| Some((e, super::pins::snapshots(world, e)?, w(fields(world, e).hunger) / 3600.0))).collect()
}

/// A replay's pins: the 1 s repeat onto vanilla's grid through `origin` (sim seconds),
/// `lastHappinessTick` on the grid point at or before it, the health check on `health`'s tick.
pub(super) fn rephase(world: &mut World, e: Entity, origin: f32, health: Option<f32>) {
    let now = ctx::now(world);
    let next = origin + (now - origin).ceil();
    let Some(mut h) = world.get_mut::<Happiness>(e) else { return };
    h.last_tick = origin + (h.last_tick - origin).floor();
    if let Some(t) = health.filter(|&t| t >= next) {
        h.next_health = t - 0.5;
    }
    ctx::invoke(world, e, timer(Timer::HappinessTick), next - now);
}

/// `QueueHappinessTick`, then the next repeat; the job runs at once, on [`tick_time`]'s clock.
pub fn queue_happiness_tick(world: &mut World, e: Entity) {
    ctx::invoke(world, e, timer(Timer::HappinessTick), 1.0);
    tick_happiness(world, e);
}

/// `TickHappiness`' `Time.time`: vanilla's frame after the invoke's, when its frames are recorded
/// (`NeedsWorkQueue` runs in ServerMgr.Update, which precedes InvokeHandler.LateUpdate); else now.
fn tick_time(world: &World, e: Entity) -> f32 {
    crate::entity::invoke::fired_at(world, e, crate::entity::invoke::Invoke::Deployable(timer(Timer::HappinessTick)))
        .and_then(|due| crate::clocks::grid::invoke_frame_time(world, due, 1))
        .unwrap_or_else(|| ctx::now(world))
}

/// port: FarmableAnimal.TickHappiness
#[crate::probe::hit]
pub fn tick_happiness(world: &mut World, e: Entity) {
    let f = fields(world, e);
    let now = tick_time(world, e);
    let coop = crate::children::parent_of(world, e).filter(|&c| ctx::is(world, c, "ChickenCoop"));
    let in_sun = coop.is_some_and(|c| super::coop::is_in_sun(world, c));
    let night = crate::metabolism::sun::is_night(world);
    let moving = ctx::has(world, e, RESERVED2);
    let sleeping = ctx::has(world, e, RESERVED3);
    let Some(mut h) = world.get_mut::<Happiness>(e) else { return };
    // Mono evaluates float expressions in double: one rounding per store, argument and return
    let per_second = |rate: f32| (w(rate) / 60.0 / 60.0) as f32;
    let num = since(now, h.last_tick);
    let decay = |v: f32, rate: f32| clamp_stat(w(v) - w(num) * w(per_second(rate)));
    h.last_tick = now;
    h.hunger = decay(h.hunger, f.hunger);
    h.thirst = decay(h.thirst, f.thirst);
    h.love = decay(h.love, f.love);
    h.sunlight = if in_sun { clamp_stat(w(h.sunlight) + w(num) * w(per_second(f.sun_up))) } else { decay(h.sunlight, f.sun_down) };
    if !night && sleeping {
        h.woken_up = now;
    }
    let eat = since(now, h.last_eat) > f.eat_every && w(h.hunger) / 100.0 <= 1.0 - w(f.per_food) * w(0.2);
    if eat {
        h.last_eat = now;
    }
    let drink = since(now, h.last_drink) > f.drink_every && w(h.thirst) / 100.0 <= 1.0 - w(f.per_drink) * w(0.5);
    if drink {
        h.last_drink = now;
    }
    let sleep = if night { (!moving).then_some(true) } else { Some(false) };
    if let Some(on) = sleep {
        ctx::set(world, e, RESERVED3, on);
    }
    if let Some(c) = coop.filter(|_| eat)
        && super::coop::use_slot(world, c, FOOD_SLOT)
        && let Some(mut h) = world.get_mut::<Happiness>(e)
    {
        h.hunger = clamp_stat(w(h.hunger) + w(f.per_food) * 100.0);
    }
    if let Some(c) = coop.filter(|_| drink)
        && super::coop::use_slot(world, c, WATER_SLOT)
        && let Some(mut h) = world.get_mut::<Happiness>(e)
    {
        h.thirst = clamp_stat(w(h.thirst) + w(f.per_drink) * 100.0);
    }
    produce_egg(world, e, &f, coop);
    check_health(world, e, &f);
}

fn w(v: f32) -> f64 {
    f64::from(v)
}

/// `Mathf.Clamp(v, 0, 100)` of a double expression passed as its float argument.
fn clamp_stat(v: f64) -> f32 {
    (v as f32).mono_clamp(0.0, MAX_STAT)
}

/// `(float)TimeSince` / `(float)TimeUntil`: `Time.time - time` (or `time - Time.time`), one rounding.
fn since(now: f32, stamp: f32) -> f32 {
    (w(now) - w(stamp)) as f32
}

/// `TimeUntil = value`: `Time.time + value`, one rounding.
fn until(now: f32, value: f32) -> f32 {
    (w(now) + w(value)) as f32
}

/// TickHappiness' egg production: a new 4–5 min (prefab) wait, then above 75 % health a
/// `Random.Range(0, 1)` roll under the happiness above 0.75 lays one in the coop.
fn produce_egg(world: &mut World, e: Entity, f: &Fields, coop: Option<Entity>) {
    const SITE: &str = "FarmableAnimal.TickHappiness";
    let now = ctx::now(world);
    let Some(h) = world.get::<Happiness>(e).cloned() else { return };
    let Some(item) = f.egg_item.as_deref().filter(|_| since(h.next_egg, now) < 0.0) else { return };
    let next = (w(crate::rand::range(world, SITE, f.egg_min, f.egg_max)) * 60.0) as f32;
    if let Some(mut h) = world.get_mut::<Happiness>(e) {
        h.next_egg = until(now, next);
    }
    let max = crate::combat::health_port::max_health(world, e);
    if ((w(crate::combat::state::health(world, e)) / w(max)) as f32) <= 0.75 {
        return;
    }
    let chance = remap_clamped(h.normalised(), 0.75, 1.0, 0.0, 1.0);
    if crate::rand::range(world, SITE, 0.0, 1.0) < chance
        && let Some(c) = coop
    {
        super::coop::spawn_food_production(world, c, item);
    }
}

/// TickHappiness' health check every `HealthChangeRate`: hurt below half happiness, else heal.
fn check_health(world: &mut World, e: Entity, f: &Fields) {
    let now = ctx::now(world);
    let Some(mut h) = world.get_mut::<Happiness>(e) else { return };
    if since(h.next_health, now) > 0.0 {
        return;
    }
    h.next_health = until(now, f.health_every);
    let happy = h.normalised();
    if happy < 0.5 {
        let num = (1.0 - w(remap_clamped(happy, 0.0, 0.5, 0.0, 1.0))) as f32;
        let amount = (w(f.health_scale) * w(num)) as f32;
        let generic = crate::truth::fields::damage_type("Generic").unwrap_or(0);
        crate::combat::hurt_call::hurt_amount(world, e, amount.abs(), generic, None, true);
    } else {
        let amount = (w(f.health_scale) * w(remap_clamped(happy, 0.5, 1.0, 0.0, 1.0))) as f32;
        heal(world, e, amount);
    }
}

/// port: BaseCombatEntity.Heal — `health = _health + amount` through the setter, SendNetworkUpdate.
#[crate::probe::hit]
fn heal(world: &mut World, e: Entity, amount: f32) {
    let old = crate::combat::state::health(world, e);
    crate::combat::health_port::set_health(world, e, (w(old) + w(amount)) as f32);
    crate::entity::network::send_network_update(world, e);
    crate::entity::rust_log::log_entry(world, e, crate::entity::rust_log::EntryType::Combat, 2, &|| format!("healed {amount}"));
}

/// FarmableAnimal.ServerPetChicken's `AnimalLove + 15`.
pub fn petted(world: &mut World, e: Entity) {
    if let Some(mut h) = world.get_mut::<Happiness>(e) {
        h.love = clamp_stat(w(h.love) + 15.0);
    }
}

/// port: FarmableAnimal.SaveToData — the stats and name over the saved record's.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let name = world.get::<super::coop::AnimalName>(e).map(|n| n.0.clone());
    let Some(h) = world.get::<Happiness>(e) else {
        if let Some(n) = name {
            msg.farmable_animal.get_or_insert_with(Default::default).animal_name = Some(n);
        }
        return;
    };
    let fa = msg.farmable_animal.get_or_insert_with(Default::default);
    (fa.hunger, fa.thirst, fa.love, fa.sunlight) = (h.hunger, h.thirst, h.love, h.sunlight);
    if let Some(n) = name {
        fa.animal_name = Some(n);
    }
}

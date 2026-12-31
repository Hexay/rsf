//! What the metabolism reads from the world: `BaseEntity.currentTemperature` (Climate, then each
//! `TriggerTemperature`), `BasePlayer.currentComfort` (`TriggerComfort`), `radiationLevel`, and
//! the clothing's cold and water protection. Heat and comfort sources (campfires, furnaces) are
//! entities carrying [`TemperatureTrigger`] / [`ComfortTrigger`]; nothing here knows ovens.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::Vec3 as PVec3;

use crate::entity::Transform;
use crate::entity::net_cached::with_query;
use crate::entity::player::{Player, flags, life};
use crate::math::mathf::{inverse_lerp, lerp};

/// A fixed `Climate.GetTemperature` everywhere (tests), over `metabolism::climate`'s curves.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ClimateTemperature(pub f32);

/// `TriggerTemperature` (not a sunlight blocker) on an entity: its sphere at `offset` from the
/// entity (world axes). Toggle `on` as the source lights and goes out.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct TemperatureTrigger {
    pub temperature: f32,
    pub trigger_size: f32,
    pub min_size: f32,
    pub offset: PVec3,
    pub on: bool,
}

/// `TriggerComfort` on an entity, at `offset` from it (world axes).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ComfortTrigger {
    pub trigger_size: f32,
    pub base_comfort: f32,
    pub min_comfort_range: f32,
    pub offset: PVec3,
    pub on: bool,
}

/// The player capsule's radius: how far outside a trigger's sphere the player still overlaps it.
const PLAYER_RADIUS: f32 = 0.5;

fn position(world: &World, e: Entity) -> PVec3 {
    world
        .get::<Transform>(e)
        .map_or(PVec3::ZERO, |t| t.position.into())
}

use crate::math::unity::distance_v as distance;

/// `WaterSystem.OceanLevel` at rest: no waves, water volumes or `WaterSystem.Collision` ignore volumes.
const OCEAN_LEVEL: f32 = 0.0;
/// The standing `playerCollider` (centre at half its height); a sleeper's is a sphere at that centre.
const COLLIDER_HEIGHT: f32 = 1.8;

/// port: BaseSubmarine.AirFactor — `Oxygen` of the submarine `player` rides (its `BlocksWaterFor`), through its seat's.
#[crate::probe::hit]
pub fn submarine_oxygen(world: &World, player: Entity) -> Option<f32> {
    let root = world.get::<crate::vehicle::mount::Mounted>(player)?.root;
    let v = &world.get::<crate::vehicle::engine::Engine>(root)?.0;
    (v.kind == rsf_vehicle::Kind::Submarine).then_some(v.sub.oxygen)
}

/// `BasePlayer.WaterFactor()`: how far up the player's capsule the water reaches (`world::player_water`).
/// TODO(exact): the `WaterFactorForPlayer` of mounts but submarines; the deep sea, where the sea at rest stands in.
pub fn water_factor(world: &World, e: Entity) -> f32 {
    if submarine_oxygen(world, e).is_some() {
        return 0.0;
    }
    crate::world::player_water::unmounted(world, e).unwrap_or_else(|| at_rest(world, e))
}

/// The factor in the sea at rest: no waves, volumes or parent.
fn at_rest(world: &World, e: Entity) -> f32 {
    let p = position(world, e);
    let sleeping = world.get::<Player>(e).is_some_and(|pl| pl.has(flags::SLEEPING));
    let half = if sleeping { 0.0 } else { COLLIDER_HEIGHT * 0.5 - PLAYER_RADIUS };
    let centre = p.y + COLLIDER_HEIGHT * 0.5;
    let (min, max) = (centre - half - PLAYER_RADIUS, centre + half + PLAYER_RADIUS);
    let terrain = world
        .get_resource::<crate::world::WorldInfo>()
        .map_or(0.0, |w| w.height.height(p.x, p.z));
    let valid = min <= OCEAN_LEVEL && max >= terrain - 1.0 && terrain < OCEAN_LEVEL + 0.015;
    if valid { inverse_lerp(min, max, OCEAN_LEVEL) } else { 0.0 }
}

/// port: TriggerTemperature.WorkoutTemperature (no sunlight blockers)
#[crate::probe::hit]
pub fn workout_temperature(t: &TemperatureTrigger, center: PVec3, at: PVec3, old: f32) -> f32 {
    let f = inverse_lerp(t.trigger_size, t.min_size, distance(center, at));
    lerp(old, t.temperature, f)
}

/// port: BaseEntity.currentTemperature — Climate, then each trigger the player overlaps.
#[crate::probe::hit]
pub fn current_temperature(world: &mut World, e: Entity) -> f32 {
    let hour = super::tod::hour(world);
    temperature_at_hour(world, e, hour)
}

/// `currentTemperature` after this frame's `TOD_Time.Update`: as invokes (`LateUpdate`) and the
/// per-player update read it (hunt-14: core-temperature targets match vanilla's probed ones more often).
pub fn late_temperature(world: &mut World, e: Entity) -> f32 {
    let hour = world.get::<super::Metabolism>(e).and_then(|m| m.frame_hour).or_else(|| super::tod::late_hour(world));
    temperature_at_hour(world, e, hour)
}

/// [`late_temperature`] in vanilla's frame at `Time.time` `frame`.
pub fn temperature_in_frame(world: &mut World, e: Entity, frame: f32) -> f32 {
    let hour = super::tod_frame::hour_in_frame(world, frame).or_else(|| super::tod::hour(world));
    temperature_at_hour(world, e, hour)
}

fn temperature_at_hour(world: &mut World, e: Entity, hour: Option<f32>) -> f32 {
    let at = position(world, e);
    let mut temp = world
        .get_resource::<ClimateTemperature>()
        .map(|c| c.0)
        .or_else(|| super::climate::temperature_at(world, at, hour?))
        .unwrap_or(15.0);
    let mut triggers: Vec<(TemperatureTrigger, PVec3)> = with_query::<(&TemperatureTrigger, &Transform), (), _>(world, |q, w| {
        q.iter(w).filter(|(t, _)| t.on).map(|(t, tf)| (*t, PVec3::from(tf.position) + t.offset)).collect()
    });
    triggers.retain(|(t, c)| distance(*c, at) <= t.trigger_size + PLAYER_RADIUS);
    for (t, center) in triggers {
        temp = workout_temperature(&t, center, at, temp);
    }
    temp
}

/// port: TriggerComfort.CalculateComfort — `others` live players also inside (sleepers half).
#[crate::probe::hit]
pub fn calculate_comfort(t: &ComfortTrigger, center: PVec3, at: PVec3, others: f32) -> f32 {
    let d = distance(center, at);
    let inner = t.min_comfort_range.mono_clamp(0.0, t.trigger_size);
    let span = t.trigger_size - inner;
    let max = if span > 0.0 { d / span } else { 0.0 };
    let falloff = 1.0 - (d - inner).mono_clamp(0.0, max);
    (t.base_comfort + 0.25 * others) * falloff
}

/// port: BasePlayer.get_currentComfort — the seat's comfort or the best trigger the player overlaps,
/// plus the `Comfort` modifier.
#[crate::probe::hit]
pub fn current_comfort(world: &mut World, e: Entity) -> f32 {
    let seated = world.get::<crate::vehicle::Mounted>(e).map_or(0.0, |m| crate::vehicle::comfort::get_comfort(world, m.seat));
    let modifier = world.get::<crate::modifiers::PlayerModifiers>(e).map_or(0.0, |m| m.get_value(crate::modifiers::Type::COMFORT, 0.0));
    trigger_comfort(world, e).max(seated) + modifier
}

fn trigger_comfort(world: &mut World, e: Entity) -> f32 {
    let at = PVec3::from(world.get::<Transform>(e).map_or(Default::default(), |t| t.position))
        + rsf_physics::v3(0.0, 0.9, 0.0);
    let triggers: Vec<(ComfortTrigger, PVec3)> = with_query::<(&ComfortTrigger, &Transform), (), _>(world, |q, w| {
        q.iter(w).filter(|(t, _)| t.on).map(|(t, tf)| (*t, PVec3::from(tf.position) + t.offset)).collect()
    });
    if triggers.is_empty() {
        return 0.0;
    }
    let others: Vec<(PVec3, f32)> = with_query::<(Entity, &Player, &Transform), (), _>(world, |q, w| {
        q.iter(w)
            .filter(|(p, _, _)| *p != e)
            .map(|(_, p, tf)| {
                let w = if p.has(flags::SLEEPING) {
                    0.5
                } else if p.lifestate != life::ALIVE {
                    0.0
                } else {
                    1.0
                };
                (tf.position.into(), w)
            })
            .collect()
    });
    let mut best = 0.0f32;
    for (t, center) in triggers {
        if distance(center, at) > t.trigger_size + PLAYER_RADIUS {
            continue;
        }
        let near: f32 = others
            .iter()
            .filter(|(p, _)| distance(*p, center) <= t.trigger_size + PLAYER_RADIUS)
            .map(|(_, w)| w)
            .sum();
        best = best.max(calculate_comfort(&t, center, at, near));
    }
    best
}

pub use super::radiation::radiation_level;

/// `Rust.DamageType.Drowned` / `ColdExposure`.
const DROWNED: usize = 4;
const COLD_EXPOSURE: usize = 18;

/// `baseProtection.amounts[ColdExposure]` and whether `[Drowned]` (waterproofing) is positive.
pub fn clothing(world: &World, e: Entity) -> (f32, bool) {
    let p = crate::combat::protection::base_protection(world, e);
    (p[COLD_EXPOSURE], p[DROWNED] > 0.0)
}

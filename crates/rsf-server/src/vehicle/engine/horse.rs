//! `RidableHorse`'s server side (docs/server/VEHICLES.md § Horses; the model:
//! `rsf_vehicle::horse`): `ServerInit`'s draws and invokes, the body the fixed step sees (the
//! world check's pins from vanilla's ` p=` dumps; without them a resting body), the dump's ` r=`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_vehicle::horse::{BREEDS, Body, Horse};
use rsf_vehicle::{Kind, Vehicle};

use super::Engine;
use crate::base::flags;
use crate::entity::Networkable;
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
use crate::persist::load::SavedRecord;

pub const UPDATE: &str = "RidableHorse.UpdateClients";
pub const DECAY: &str = "RidableHorse.HorseDecay";
const SITE: &str = "RidableHorse.ServerInit";

/// Vanilla's horse body per (tag, scenario frame), from the world check's ` p=` dumps, and the
/// avoidance state after each step (` r=` field 13).
#[derive(Resource, Debug, Default)]
pub struct HorsePins(pub HashMap<(String, u32), Pin>);

#[derive(Debug, Clone, Copy, Default)]
pub struct Pin {
    pub asleep: bool,
    pub grounded: bool,
    pub normal_variation: f32,
    pub x: f32,
    pub z: f32,
    pub avoid_dir: i32,
    pub forward_speed: f32,
    pub angular_speed: f32,
    pub stand_clear: bool,
    pub avoiding: bool,
}

/// port: RidableHorse.ServerInit — `SetBreed(Random.Range(0, breeds.Length))`, then (after
/// base.ServerInit) `InvokeRandomized(UpdateClients, 0, 0.333, 0.1)` and
/// `InvokeRandomized(HorseDecay, Random.Range(30, 60), 60, 6)` (lockstep's invoke list; else the
/// vehicle's own `UpdateClients` cadence, `vehicle::frame`). A loaded horse's `Load` follows
/// (SaveRestore spawns before it loads): its saved breed and stamina replace ServerInit's.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let loaded = world.get::<SavedRecord>(e).is_some();
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    // a live snapshot's horse was mid-run (no ServerInit draws or invokes): it keeps its saved model
    if loaded && world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        insert_engine(world, e, id, 0);
        let led_by = world.get::<SavedRecord>(e).and_then(|r| r.0.horse.as_deref()).map_or(0, |h| h.player_leading_id.0);
        if let Some(mut v) = world.get_mut::<crate::vehicle::Vehicle>(e) {
            v.lead.id = led_by;
        }
        return;
    }
    let breed = crate::rand::unpinned_range_int(world, SITE, 0, BREEDS as i32);
    // SpawnWildSaddle → SetSeatCount(1); a loaded horse's saved flags win (its Load follows)
    if !loaded {
        flags::set_local(world, e, flags::RESERVED9, true);
    }
    let decay = crate::rand::unpinned_range(world, SITE, 30.0, 60.0);
    insert_engine(world, e, id, breed);
    // a replay pins the body (`vehicle_tracks`, read by [`body`]) and the updates (`track::UpdatePins`): no invokes
    // Gotcha: every sim holds a (default) SpawnPins; a replay is its pins' clock running.
    if crate::vehicle::pins::replaying(world) || !world.contains_resource::<InvokeHandler>() {
        return;
    }
    invoke_randomized(world, e, UPDATE, 0.0, 0.333, 0.1);
    invoke_randomized(world, e, DECAY, decay, 60.0, 6.0);
    if let Some(mut v) = world.get_mut::<crate::vehicle::Vehicle>(e) {
        v.lockstep = true;
    }
}

/// The horse model as ServerInit leaves it (`breed`), a loaded horse's saved breed and stamina
/// over it (the movement's part of RidableHorse.Load, rsf_vehicle::horse_save::horse_load).
fn insert_engine(world: &mut World, e: Entity, id: u64, breed: i32) {
    let mut horse = Horse::new(breed);
    horse.equipment_speed_mod = crate::vehicle::horse_inventory::equipment_speed_mod(world, e);
    // TODO(exact): a loaded one's boot steps sent it before anyone subscribed
    horse.modifiers_dirty = world.get::<SavedRecord>(e).is_none();
    if let Some(saved) = world.get::<SavedRecord>(e).and_then(|r| r.0.horse.as_deref()) {
        (horse.breed, horse.stamina, horse.max_stamina) = (saved.breed_index, saved.stamina, saved.max_stamina);
    }
    world.entity_mut(e).insert(Engine(Vehicle { id, kind: Kind::Horse, horse, ..Default::default() }));
    let modifiers = world.get::<SavedRecord>(e).and_then(|r| r.0.horse.as_deref()?.modifiers.clone());
    crate::vehicle::horse_meal::start(world, e, modifiers.as_deref());
    #[cfg(feature = "physx")]
    if world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.physx && c.physx_rides) {
        crate::vehicle::car_body_live::create(world, e);
    }
}

/// RidableHorse.AttemptMount's seat (its checks: `horse_mount`): a single saddle's is `mountPoints[0]`,
/// a double's the driver's `[1]`, else (taken, or a restrained player) the passenger's `[2]`;
/// `Some(None)` without one, `None` for anything but a horse.
pub fn saddle(world: &mut World, e: Entity, restrained: bool) -> Option<Option<Entity>> {
    if !crate::vehicle::prefab(world, e).is_some_and(|i| i.is("RidableHorse")) {
        return None;
    }
    let seats = super::car::seats(world, e);
    if has_single_saddle(world, e) && !restrained {
        return Some(seats.first().copied());
    }
    if !has_double_saddle(world, e) {
        return Some(None);
    }
    let driver = seats.get(1).is_some_and(|&s| crate::vehicle::mount::mounted_on(world, s).is_some());
    Some(seats.get(if driver || restrained { 2 } else { 1 }).copied())
}

/// port: RidableHorse.get_HasSingleSaddle — `Reserved9`.
#[crate::probe::hit]
pub fn has_single_saddle(world: &World, e: Entity) -> bool {
    flags::has(world, e, flags::RESERVED9)
}

pub use crate::emit::live::getters::horse_has_double_saddle as has_double_saddle;

/// port: RidableHorse.MaxMounted (`GetSeatCapacity`: double saddle 2, single 1, none 0); `None`
/// for anything but a horse.
#[crate::probe::hit]
pub fn max_mounted(world: &World, e: Entity) -> Option<usize> {
    crate::vehicle::prefab(world, e).filter(|i| i.is("RidableHorse"))?;
    usize::try_from(rsf_vehicle::horse_parts::seat_capacity(flags::get(world, e))).ok()
}

/// The pin at the scenario frame `k` frames on (0: the body before this step, 1: after it).
fn pin(world: &World, e: Entity, k: u32) -> Option<Pin> {
    let (tags, frame) = world.get_resource::<crate::scenario::Scenario>()?.tags();
    let tag = tags.iter().find(|(_, x)| **x == e)?.0.clone();
    world.get_resource::<HorsePins>()?.0.get(&(tag, frame + k)).copied()
}

/// `TopologyMap.GetTopology(transform.position)`
fn topology(world: &World, x: f32, z: f32) -> i32 {
    world.get_resource::<crate::populate::Spawner>().map(|s| s.layers()).map_or(0, |l| l.topology.topology(l.normalize(x), l.normalize(z)))
}

/// What the fixed step sees: the pinned body (sleep, spin, position before the step; rays, casts
/// and the avoidance outcome of the step), else the body where it stands, its ground sampled (`horse_ground`), its
/// sleep and speed a replay's tracked ones, at rest without a track.
/// TODO(exact): `AutoAvoidObstacles`' casts and the stand check; a tracked body's spin.
pub fn body(world: &World, e: Entity) -> Body {
    let (Some(before), Some(after)) = (pin(world, e, 0), pin(world, e, 1)) else {
        let p = crate::entity::bounds::world_frame(world, e).0;
        let super::horse_ground::Ground { grounded, normal_variation, last_sample_hit, normals } = super::horse_ground::sample(world, e).unwrap_or_default();
        let tracked = world.get::<crate::vehicle::track::Track>(e).is_some();
        let (asleep, forward_speed) = if tracked { (crate::vehicle::track_pins::body_sleeping(world, e), crate::vehicle::hurt_tick::speed(world, e)) } else { (None, 0.0) };
        let body = Body { asleep, forward_speed, topology: topology(world, p.x, p.z), grounded, normal_variation, last_sample_hit, ..Default::default() };
        #[cfg(feature = "physx")]
        let body = if tracked { body } else { crate::vehicle::horse_px::body(world, e, normals, body) };
        #[cfg(not(feature = "physx"))]
        let _ = normals;
        return body;
    };
    Body {
        asleep: Some(before.asleep),
        angular_speed: before.angular_speed,
        forward_speed: before.forward_speed,
        topology: topology(world, before.x, before.z),
        grounded: after.grounded,
        normal_variation: after.normal_variation,
        last_sample_hit: true,
        obstacle: after.avoiding,
        avoid_dir: after.avoid_dir,
        stand_clear: before.stand_clear,
        rig: None,
    }
}

fn b(f: f32) -> String {
    format!("0x{:08x}", f.to_bits())
}

fn cs(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}

/// The dump's ` r=` (tools/tap ScenarioHorse.cs).
pub fn dump(h: &Horse) -> String {
    let f = [h.stamina, h.max_stamina, h.throttle, h.steer, h.steer_down, h.sprint_hold, h.last_duck_tap].map(b).join(":");
    format!(
        "r={}:{f}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
        h.gait,
        cs(h.duck_double_tapped),
        b(h.next_terrain_check),
        cs(h.on_ideal),
        b(h.next_ground_check),
        b(h.next_avoid_check),
        u8::from(h.avoiding),
        b(h.last_moving),
        b(h.last_rough),
        cs(h.standing),
        b(h.next_stand),
        b(h.last_ridden),
        cs(h.was_sleeping),
        h.breed
    )
}

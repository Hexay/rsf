//! The CH47 Chinook (`CH47HelicopterAIController` + `CH47AIBrain`, docs/server/EVENTS.md § CH47):
//! spawned offshore by the `event_cargoheli` event. Ported: the brain's states and decisions
//! (`brain`), the flight inputs, altitude and forces it computes (`flight`), the patrol point
//! (`path`), its gunners and crate (`crew`). The body's motion is PhysX: a replay or the world
//! check pins vanilla's poses (`pins`); live, `body` integrates the forces.

mod body;
pub mod brain;
pub mod controller_port;
mod crew;
pub mod data;
pub mod dump;
mod flight;
pub(super) mod path;
pub mod pins;
pub mod reinforce;
mod states;
pub mod weights;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use crate::entity::invoke_handler::{self, InvokeHandler};

pub use flight::fixed_update;

/// `BaseHelicopter.HelicopterInputState`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    pub throttle: f32,
    pub roll: f32,
    pub yaw: f32,
    pub pitch: f32,
}

/// CH47HelicopterAIController's runtime fields, BaseHelicopter's flight state, the body's pose and
/// velocities, and the brain (vanilla names in `dump`).
#[derive(Component, Debug, Clone)]
pub struct Ch47 {
    pub pos: PVec3,
    pub rot: Quat,
    pub vel: PVec3,
    pub angvel: PVec3,
    pub num_crates: i32,
    pub should_land: bool,
    pub landing_target: PVec3,
    pub aim_override: bool,
    pub aim_dir: PVec3,
    pub move_target: PVec3,
    pub alt_override: f32,
    pub desired_alt: f32,
    pub alt_protection: bool,
    pub hover_height: f32,
    pub throttle: f32,
    pub avg_thrust: f32,
    pub avg_terrain: f32,
    pub hover_force_scale: f32,
    pub input: Input,
    /// `parentedNpcs` (BaseNPC2 passengers: none of the event's prefabs).
    pub parented: Vec<Entity>,
    pub brain: brain::Brain,
}

impl Ch47 {
    fn new(pos: PVec3, rot: Quat) -> Self {
        Self {
            pos,
            rot,
            vel: PVec3::ZERO,
            angvel: PVec3::ZERO,
            num_crates: 1,
            should_land: false,
            landing_target: PVec3::ZERO,
            aim_override: false,
            aim_dir: v3(0.0, 0.0, 1.0),
            move_target: pos,
            alt_override: 0.0,
            desired_alt: 0.0,
            alt_protection: true,
            hover_height: 30.0,
            throttle: 0.0,
            avg_thrust: 0.0,
            avg_terrain: 0.0,
            hover_force_scale: 0.99,
            input: Input::default(),
            parented: Vec::new(),
            brain: brain::Brain::default(),
        }
    }
}

pub fn install(world: &mut World) {
    data::install(world);
}

/// port: CH47HelicopterAIController.TriggeredEventSpawn — before `Spawn`: offshore, 30 m above the
/// calm sea.
#[crate::probe::hit]
pub fn triggered_event_spawn(world: &mut World, e: Entity) {
    if !super::is(world, e, "CH47HelicopterAIController") {
        return;
    }
    let mut p = super::heli::places::random_point_offshore(world);
    p.y = super::cargo::water_surface(world, p) + 30.0;
    if let Some(mut tf) = world.get_mut::<crate::entity::Transform>(e) {
        tf.position = p.into();
    }
}

/// port: CH47HelicopterAIController.ServerInit — `CheckSpawnScientists` in 0.25 s, the move target
/// where it spawned; the brain's `Start` (states, no draws). The map marker and seats are
/// children.json's.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::is(world, e, "CH47HelicopterAIController") || world.get::<Ch47>(e).is_some() {
        return;
    }
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let rot = crate::entity::bounds::rotation_of(world, e);
    world.entity_mut(e).insert(Ch47::new(pos, rot));
    // The prefab's globalBroadcast (MainIsland): vanilla's root snapshot carries group 2.
    crate::entity::groups::set_global_broadcast_in(world, e, crate::entity::visibility::MAIN_ISLAND_GROUP);
    timer(world, e, Timer::CheckSpawnScientists, 0.25);
}

/// The CH47's delayed calls, all one-shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    CheckSpawnScientists,
    SpawnScientists,
    DelayedKill,
    UnHostile,
}

const ALL: [Timer; 4] = [Timer::CheckSpawnScientists, Timer::SpawnScientists, Timer::DelayedKill, Timer::UnHostile];

impl Timer {
    fn method(self) -> &'static str {
        match self {
            Self::CheckSpawnScientists => "CH47HelicopterAIController.CheckSpawnScientists",
            Self::SpawnScientists => "CH47HelicopterAIController.SpawnScientists",
            Self::DelayedKill => "CH47HelicopterAIController.DelayedKill",
            Self::UnHostile => "CH47HelicopterAIController.UnHostile",
        }
    }
}

/// `Invoke(t, delay)`: on lockstep's `InvokeHandler` when there is one, else `entity::invoke`.
fn timer(world: &mut World, e: Entity, t: Timer, delay: f32) {
    if world.contains_resource::<InvokeHandler>() {
        return invoke_handler::invoke_randomized(world, e, t.method(), delay, -1.0, 0.0);
    }
    crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::Event(super::Timer::Ch47(t)), delay);
}

/// `CancelInvoke(t)`.
fn cancel(world: &mut World, e: Entity, t: Timer) {
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        let key = invoke_handler::Key::named(e, t.method());
        h.queue_remove(invoke_handler::InvokeAction { key, id: 0, initial: 0.0, repeat: -1.0, random: 0.0 });
    }
    crate::entity::invoke::cancel(world, e, crate::entity::invoke::Invoke::Event(super::Timer::Ch47(t)));
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::CheckSpawnScientists => crew::check_spawn_scientists(world, e),
        Timer::SpawnScientists => crew::spawn_scientists(world, e),
        Timer::DelayedKill => crew::delayed_kill(world, e),
        Timer::UnHostile => crew::un_hostile(world, e),
    }
}

/// The lockstep handler's run of a `CH47HelicopterAIController.*` invoke; false for other methods.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    ALL.into_iter().find(|t| t.method() == method).is_some_and(|t| {
        run_timer(world, e, t);
        true
    })
}

/// `f` on the CH47's state, written back after.
fn with_ch47<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut Ch47) -> R) -> Option<R> {
    let mut h = world.get::<Ch47>(e)?.clone();
    let r = f(world, &mut h);
    if world.get_entity(e).is_ok() && world.get::<Ch47>(e).is_some() {
        world.entity_mut(e).insert(h);
    }
    Some(r)
}

/// `rsf.call` on a CH47: `SetLandingTarget x,y,z`, `DropCrate`, `ForceSetAge <age>`.
pub fn scenario_call(world: &mut World, e: Entity, method: &str, args: &[String]) -> bool {
    match method {
        "SetLandingTarget" => {
            let Some(p) = args.first().and_then(|a| parse_v3(a)) else { return false };
            with_ch47(world, e, |_, h| {
                h.should_land = true;
                h.landing_target = p;
                h.num_crates = 0;
            })
            .is_some()
        }
        "DropCrate" => with_ch47(world, e, |w, h| crew::drop_crate(w, e, h)).is_some(),
        // the reinforcements' trigger, without a hacking player
        "StartHacking" if crate::events::is(world, e, "HackableLockedCrate") => {
            crate::loot::hackable::start_hacking(world, e);
            true
        }
        "ForceSetAge" => {
            let Some(age) = args.first().and_then(|a| a.parse::<f32>().ok()) else { return false };
            with_ch47(world, e, |_, h| h.brain.age = age).is_some()
        }
        _ => false,
    }
}

fn parse_v3(s: &str) -> Option<PVec3> {
    let c: Vec<f32> = s.split(',').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    (c.len() == 3).then(|| v3(c[0], c[1], c[2]))
}

/// port: WaterLevel.GetWaterOrTerrainSurface(pos, waves: false, volumes: false) — above the water
/// the info is invalid, so the water level and the terrain height, whichever is higher.
#[crate::probe::hit]
pub fn water_or_terrain_surface(world: &World, p: PVec3) -> f32 {
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p.x, p.z));
    crate::math::mathf::max(super::cargo::water_surface(world, p), terrain)
}

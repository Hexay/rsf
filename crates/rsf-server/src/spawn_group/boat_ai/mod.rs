//! A BoatGroupSpawner boat's AI driver (`BoatAI`). Its `AIDriverUpdateLoop` invoke queues the
//! tick (`BoatAI.BoatWorkQueue`), which `ServerMgr.Update` runs the next frame (`run_queue`).
//! Ours keeps the BoatAI's state on the boat (`Brain`). The steering and gas reach the boat
//! engine; the boat body is not simulated (VEHICLES.md § Physics boundary).

pub mod avoid;
pub mod context;
pub mod coordination;
mod fuel;
pub mod load;
pub mod point_target_port;
mod load_fields;
pub mod night;
pub mod states;
pub mod target;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use crate::math::unity;
use crate::truth::npc_fields::BoatAiFields;
use target::Target;

/// The BoatAI's state, on its boat.
#[derive(Component, Debug, Clone)]
pub struct Brain {
    pub ai: Entity,
    pub fields: BoatAiFields,
    /// `_setupRan` (SetupInternal ran: `_boat` and the state cache exist).
    pub setup: bool,
    /// The starts of `_timeSinceSpawned`, `_timeSinceThought`, `_timeSinceSleepy`,
    /// `timeSinceAvoidanceUpdate` and the boat's `timeSinceLastAIUpdate`.
    pub spawned: f32,
    pub thought: f32,
    pub sleepy: f32,
    pub avoidance: f32,
    pub last_ai_update: f32,
    pub feelers: [Option<f32>; 8],
    pub ctx: context::Context,
    pub states: states::States,
    pub target: Option<Target>,
    /// `ProtectionCenter`, `ProtectionRadius`.
    pub protection: (Vec3, f32),
    pub group: i32,
    pub drive_dir: i32,
    pub drive_lock: f32,
    pub stuck: f32,
    pub last_pos: Vec3,
    pub driver: Option<Entity>,
    pub spawned_scientists: bool,
    pub killed_scientists: bool,
}

impl Brain {
    pub fn new(ai: Entity, fields: BoatAiFields) -> Self {
        Self {
            ai,
            fields,
            setup: false,
            spawned: 0.0,
            thought: 0.0,
            sleepy: 0.0,
            avoidance: 0.0,
            last_ai_update: 0.0,
            feelers: [None; 8],
            ctx: context::Context::default(),
            states: states::States::default(),
            target: None,
            protection: (Vec3::ZERO, 0.0),
            group: -1,
            drive_dir: 1,
            drive_lock: 0.0,
            stuck: 0.0,
            last_pos: Vec3::ZERO,
            driver: None,
            spawned_scientists: false,
            killed_scientists: false,
        }
    }

    pub fn has_protection(&self) -> bool {
        self.protection.1 > 0.0
    }
}

/// `BoatAI.BoatWorkQueue`: (boat, delta) in order, one per boat.
#[derive(Resource, Debug, Default)]
pub struct WorkQueue(Vec<(Entity, f32)>);

/// `transform.position` / `rotation` in world space.
pub fn pose(world: &World, e: Entity) -> (Vec3, Quat) {
    crate::entity::bounds::world_frame(world, e)
}

/// The BoatAI's own `transform.position` (a child of the boat).
pub fn ai_pos(world: &World, b: &Brain) -> Vec3 {
    pose(world, b.ai).0
}

/// Runs `f` on a copy of `boat`'s brain, written back after. Gotcha: a take/insert would move
/// the boat between archetypes and reorder the vehicle queries.
pub fn with_brain(world: &mut World, boat: Entity, f: impl FnOnce(&mut World, &mut Brain)) {
    let Some(mut b) = world.get::<Brain>(boat).cloned() else { return };
    f(world, &mut b);
    if let Some(mut slot) = world.get_mut::<Brain>(boat) {
        *slot = b;
    }
}

/// port: BoatAI.StartEngine — a boat without our engine still takes EngineToggle's forced
/// HasFuel draw.
#[crate::probe::hit]
fn start_engine(world: &mut World, boat: Entity) {
    if !crate::vehicle::engine::boat_ai_start_engine(world, boat) {
        crate::rand::range(world, "EntityFuelSystem.HasFuel", 1.0, 2.0);
    }
}

/// port: BaseVehicle.AIDriverUpdateLoop → InputProvider.OnTick — queues the tick with the time
/// since the last loop.
#[crate::probe::hit]
pub fn driver_update_loop(world: &mut World, boat: Entity) {
    let now = crate::determinism::start::time(world);
    let Some(mut b) = world.get_mut::<Brain>(boat) else { return };
    let delta = now - b.last_ai_update;
    b.last_ai_update = now;
    let mut q = world.get_resource_or_insert_with(WorkQueue::default);
    if !q.0.iter().any(|&(e, _)| e == boat) {
        q.0.push((boat, delta));
    }
}

/// `ServerMgr.Update`'s `BoatWorkQueue.RunQueue`, drained whole (tools/tap RSF_DETERMINISM).
pub fn run_queue(world: &mut World) {
    let Some(jobs) = world.get_resource_mut::<WorkQueue>().map(|mut q| std::mem::take(&mut q.0)) else { return };
    for (boat, delta) in jobs {
        let ai_valid = world.get::<Brain>(boat).is_some_and(|b| world.get::<crate::entity::Networkable>(b.ai).is_some());
        if ai_valid {
            with_brain(world, boat, |w, b| on_tick(w, boat, b, delta));
        }
    }
}

/// port: BoatAI.OnTick — the sleep gate (`allow_sleeping` default off) holds. Gotcha: `HasCloseConnections` is any connected player within 750 m, not the
/// network group's subscribers; mounted player sync is not ported.
#[crate::probe::hit]
fn on_tick(world: &mut World, boat: Entity, b: &mut Brain, delta: f32) {
    if !b.setup {
        return;
    }
    if b.spawned_scientists && b.driver.is_none_or(|d| world.get_entity(d).is_err() || crate::combat::state::is_dead(world, d)) {
        return remove_ai(world, boat, b);
    }
    crate::vehicle::engine::boat_ai_gas(world, boat, 0.0);
    if crate::determinism::start::time(world) - b.spawned < 5.0 {
        return;
    }
    if !has_close_connections(world, pose(world, boat).0, 750.0) && !target::valid(world, boat, b) {
        return;
    }
    if !crate::npc::ai_move(world) {
        return;
    }
    b.ctx = context::Context::default();
    fuel::ensure_has_fuel(world, boat);
    crate::vehicle::engine::boat_ai_heartbeat(world, boat);
    avoid::avoid_obstacles(world, boat, b);
    target::run_think(world, boat, b);
    start_engine(world, boat);
    states::update(world, boat, b, delta);
    steer(world, boat, b, delta);
}

/// OnTick's drive: steer at the best context direction, reverse when stuck facing away.
fn steer(world: &mut World, boat: Entity, b: &mut Brain, delta: f32) {
    let best = b.ctx.best_direction();
    let (pos, rot) = pose(world, boat);
    let unit = unity::normalized_v(best);
    let mut steering = context::steer_to(pos, rot, pos + unit * 10.0);
    let facing = unity::dot_v(unity::rotate(rot, unity::FORWARD), unit);
    let mag = unity::magnitude(best);
    let mut moved = pos - b.last_pos;
    b.last_pos = pos;
    moved.y = 0.0;
    let speed = unity::magnitude(moved) / delta.max(0.001);
    b.stuck = if unity::sqr_magnitude(best) > f32::from_bits(1) && speed < 0.6 { b.stuck + delta } else { 0.0 };
    let stuck = b.stuck >= 1.0;
    if b.drive_lock <= 0.0 {
        if b.drive_dir == 1 && stuck && facing < -0.4 {
            (b.drive_dir, b.drive_lock) = (-1, 0.4);
        } else if b.drive_dir == -1 && facing > -0.15 {
            (b.drive_dir, b.drive_lock) = (1, 0.4);
        }
    } else {
        b.drive_lock -= delta;
    }
    // `max_speed_percentage` (server var, default)
    let mut gas = if best == Vec3::ZERO { 0.0 } else { (mag * b.drive_dir as f32).clamp(-0.9, 0.9) };
    if b.drive_dir < 0 {
        steering = -steering;
    }
    if b.target.clone().and_then(|t| t.position(world, boat)).is_some_and(|at| context::distance_2d(pos, at) < 5.0) {
        gas = 0.0;
    }
    crate::vehicle::engine::boat_ai_input(world, boat, steering, gas);
}

/// `BaseNetworkable.HasCloseConnections` (see `on_tick`).
fn has_close_connections(world: &World, at: Vec3, dist: f32) -> bool {
    let Some(c) = world.get_resource::<crate::conn::Connections>() else { return false };
    c.0.values().any(|&e| world.get::<crate::entity::player::Player>(e).is_some() && unity::magnitude(pose(world, e).0 - at) <= dist)
}

/// port: BoatAI.KillAllRemainingScientists(bool) (skipLoot: false),the boat's `OnDismountAll` — each
/// living NPC on its seats dies with a corpse. Gotcha: `RemoveAI` leaves the handler subscribed.
/// TODO: `BoatDied` (the boat's `Died`) calls it too.
#[crate::probe::hit]
pub fn kill_all_remaining_scientists(world: &mut World, boat: Entity) {
    let Some(b) = world.get::<Brain>(boat) else { return };
    let run = b.spawned_scientists && !b.killed_scientists;
    if let Some(mut b) = world.get_mut::<Brain>(boat) {
        b.killed_scientists = true;
    }
    if !run {
        return;
    }
    for seat in crate::vehicle::seats_of(world, boat) {
        let Some(npc) = crate::vehicle::mount::mounted_on(world, seat).filter(|&n| crate::npc::is(world, n)) else { continue };
        if crate::combat::hurt::die(world, npc) {
            crate::npc::corpse::on_killed(world, npc);
        }
    }
}

/// port: BoatAI.RemoveAI — the AI stops the engine and leaves the boat (its oil rig manager
/// forgets the boat); `LoadMode = KillAi` (its disk Save then writes nothing; it dies here anyway).
#[crate::probe::hit]
fn remove_ai(world: &mut World, boat: Entity, b: &mut Brain) {
    crate::vehicle::engine::boat_ai_stop_engine(world, boat);
    load::set_load_mode(world, b.ai, load::LoadMode::KillAi);
    if b.target.is_some() {
        target::clear(world, boat, b);
    }
    states::exit_state(b);
    crate::entity::invoke_handler::cancel_invoke(world, boat, "BaseVehicle.AIDriverUpdateLoop");
    coordination::unregister(world, boat);
    if b.group != -1 {
        coordination::remove_from_group(world, boat, b);
    }
    super::boat::ai_destroyed(world, boat);
    b.setup = false;
    let ai = b.ai;
    if world.get_entity(ai).is_ok() {
        crate::entity::kill::kill(world, ai);
    }
}

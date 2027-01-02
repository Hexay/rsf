//! `+rsf.physx 1` (cargo feature `physx`): dropped items are PhysX 4.1.2 rigid bodies, as
//! vanilla's are, in place of the sphere (`integrate`). One scene on the sim thread (a non-send
//! resource, there from the first step on, built before it: `prepared`), stepped at the 16 Hz fixed step on `PhysicsClock`; statics
//! load per cell around the bodies (`cells`). Design and limits: docs/server/PHYSX.md.

pub mod actor_pose;
mod bodies;
pub mod boat;
pub mod boat_com;
pub mod boat_forces;
pub mod buoyancy;
mod buoyancy_cycle;
mod buoyancy_defs;
pub mod buoyancy_fields;
mod buoyancy_start;
pub mod car_shapes;
pub(crate) mod car_trace;
pub mod car_hold;
pub mod car_door;
mod car_update;
pub mod balloon;
pub mod cars;
pub mod tow_joints;
mod cells;
mod census;
mod contact_trace;
pub mod dpv_drive;
mod entity_actors;
mod grid;
mod ground_collision;
mod ids;
pub mod heli_collision;
pub mod heli_wheel_effects;
pub mod horse_collision;
mod impacts;
pub mod interp;
pub mod kayak;
mod kinds;
mod load_join;
pub mod delivery_drone;
pub mod parachute;
pub mod player_boat;
mod player_boat_collision;
mod player_boat_drag;
mod player_boat_engines;
mod player_boat_points;
pub mod player_boat_sails;
mod player_boat_speed;
pub mod player_boat_step;
pub mod push;
pub mod prepared;
mod put_back;
pub mod ram_hinge;
mod rb_flags;
mod reference;
mod resting;
pub mod rides;
mod saved;
mod step_times;
mod sub_collision;
pub mod sub_drive;
pub mod thrown;
pub mod thrown_only;
pub mod wheel_ids;
pub mod wheel_stand_ins;

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::ColliderLibrary;

use crate::config::ServerConfig;

pub use bodies::{launch_spinning, spawned};
pub use put_back::move_body;
pub(super) use put_back::{drop_body, has_body, live_pose, set_velocities, stop_at, velocities};
pub use reference::claim as claim_reference;

/// A body simulated by PhysX: its id, or until the next step adds it, its launch velocity and
/// angular velocity (`asleep`: a saved body at rest).
#[derive(Component, Debug, Clone, Copy)]
pub enum PhysxBody {
    Pending { v: [f32; 3], w: [f32; 3], asleep: bool },
    Live { id: u32, asleep: bool },
    /// No body could be made (no colliders): left where it is.
    Left,
}

/// The scene and what feeds it.
pub struct Scene {
    /// Gotcha: before `cars`: a joint must drop before its bodies.
    tows: Vec<tow_joints::TowJoint>,
    /// Gotcha: before `world`: a car's vehicle must drop first.
    pub cars: Vec<cars::CarPx>,
    /// Gotcha: before `world`, as the cars.
    stand_ins: wheel_stand_ins::StandIns,
    wheel_ids: wheel_ids::WheelIds,
    rides: Vec<rides::RidePx>,
    /// Rides whose dynamic actor failed: entity_actors keeps them kinematic.
    rides_failed: bevy_ecs::entity::EntityHashSet,
    pub world: rsf_physx::World,
    /// Unity's layer collision matrix (a wheel's raycast mask is its layer's row).
    collides: crate::truth::layers::Matrix,
    /// `Physics::world_models`.
    models: Arc<ColliderLibrary>,
    cells: cells::Cells,
    /// Live body ids as of the last step (`bodies::remove_gone`).
    bodies: Vec<u32>,
    /// `resting::disturbed`'s; None since the last step.
    touched_at_rest: Option<bevy_ecs::entity::EntityHashSet>,
    /// Each held boat's `Buoyancy` state; here rather than a component, which would move the
    /// boat's archetype and reorder queries (docs on Bevy order).
    buoyancy: bevy_ecs::entity::EntityHashMap<buoyancy_defs::Buoyancy>,
    /// Bodies whose Buoyancy `Sleep` disabled (`buoyancy`); here for the same reason.
    buoyancy_off: bevy_ecs::entity::EntityHashSet,
    /// Kayaks whose `BuoyancyPriority` is Low (`kayak`); here for the same reason.
    low_priority: bevy_ecs::entity::EntityHashSet,
    /// Boats and submarines whose `prevSleeping` is true (`buoyancy::server_wakes`); here for the same reason.
    prev_sleeping: bevy_ecs::entity::EntityHashSet,
    /// Each submarine's hits since its last collision damage; here for the same reason.
    sub_hits: bevy_ecs::entity::EntityHashMap<sub_collision::Hits>,
    /// Each held player boat's own Buoyancy and state; here for the same reason.
    player_boats: bevy_ecs::entity::EntityHashMap<player_boat_step::Own>,
    /// Each sail's `timeUntilLoweredRaised` as the time it stands for; here for the same reason.
    sail_waits: bevy_ecs::entity::EntityHashMap<f32>,
    /// Sails whose `ToggleColliders` never ran: both cloth colliders are active; here for the same reason.
    fresh_sails: bevy_ecs::entity::EntityHashSet,
    /// `MotorRowboat.startedFlip` of each rowboat pushed upright; here for the same reason.
    flips: bevy_ecs::entity::EntityHashMap<f32>,
    times: step_times::StepTimes,
    census: census::Census,
}

/// Whether `+rsf.physx` is on (and the feature built).
pub fn enabled(world: &World) -> bool {
    world.get_resource::<ServerConfig>().is_some_and(|c| c.physx)
}

/// Whether the scene simulates `e` as a ride (`rides`): a replay's pinned poses don't move it.
pub fn holds_ride(world: &World, e: Entity) -> bool {
    world.get_non_send::<Scene>().is_some_and(|s| s.rides.iter().any(|r| r.e == e))
}

/// Whether PhysX takes `e`'s launch: a dropped item, bag or corpse (`kinds`).
pub fn takes(world: &World, e: Entity) -> bool {
    enabled(world) && kinds::kind(world, e).is_some()
}

fn init(world: &mut World) -> Result<(), String> {
    let scene = match prepared::take(world) {
        Some(s) => s,
        None => build(world)?,
    };
    world.insert_non_send(scene);
    Ok(())
}

/// PhysX's scene with `cfg`'s collision matrix, nothing in it.
pub(super) fn empty_scene(cfg: &ServerConfig) -> Result<(rsf_physx::World, crate::truth::layers::Matrix), String> {
    cfg.colliders.as_ref().ok_or("rsf.physx needs rsf.colliders")?;
    let collides = crate::truth::layers::load(&cfg.truth)?;
    let px = rsf_physx::World::new(&rsf_physx::dropped::scene_cfg(collides)).ok_or("PhysX scene creation failed")?;
    Ok((px, collides))
}

fn build(world: &World) -> Result<Scene, String> {
    let cfg = world.resource::<ServerConfig>().clone();
    let (mut px, collides) = empty_scene(&cfg)?;
    let map = crate::physics::parse_map(&cfg.map).map_err(|e| format!("{e:?}"))?;
    let physics = world.resource::<crate::physics::Physics>();
    let (library, models) = (physics.library.clone(), physics.world_models.clone());
    ids::keep_apart(&mut px);
    let cells = cells::Cells::new(&map, library, &mut px, &collides)?;
    tracing::info!("physx: scene up ({} world models)", models.prefab_count());
    Ok(Scene {
        tows: Vec::new(),
        cars: Vec::new(),
        stand_ins: Default::default(),
        wheel_ids: Default::default(),
        rides: Vec::new(),
        rides_failed: Default::default(),
        world: px,
        collides,
        models,
        cells,
        bodies: Vec::new(),
        touched_at_rest: None,
        buoyancy: Default::default(),
        buoyancy_off: Default::default(),
        low_priority: Default::default(),
        prev_sleeping: Default::default(),
        sub_hits: Default::default(),
        player_boats: Default::default(),
        sail_waits: Default::default(),
        fresh_sails: Default::default(),
        flips: Default::default(),
        times: Default::default(),
        census: Default::default(),
    })
}

/// Vanilla's scene exists from boot: the first fixed step (or car FixedUpdate) makes ours, whatever the save
/// holds. False when PhysX failed and is now off.
fn ensure_scene(world: &mut World) -> bool {
    if world.get_non_send::<Scene>().is_some() {
        return true;
    }
    if !try_init(world) {
        return false;
    }
    bodies::adopt_saved_at_load(world);
    wheel_ids::sync(world);
    load_join::join(world);
    true
}

/// [`init`]; PhysX is off for good when it fails.
fn try_init(world: &mut World) -> bool {
    let Err(e) = init(world) else { return true };
    tracing::error!("physx: {e}; PhysX off, later drops use the sphere");
    if let Some(mut c) = world.get_resource_mut::<ServerConfig>() {
        (c.physx, c.physx_thrown) = (false, false);
    }
    false
}

/// Before a fixed step's VehicleFixedUpdates: cars join the scene first, as a Unity car's Rigidbody exists when
/// its scripts run (its first step brakes, not rolls free).
pub fn cars_before_fixed_update(world: &mut World) {
    if enabled(world) && !cars::wanted(world).is_empty() && ensure_scene(world) {
        wheel_ids::sync(world);
        cars::sync(world);
    }
}

/// A fixed step of whatever PhysX has: everything (`simulate`), the thrown bodies (`thrown_only`) or nothing.
pub fn fixed_step(world: &mut World, now: f32) {
    if enabled(world) {
        simulate(world, now);
        interp::after_step(world);
    } else if thrown_only::on(world) {
        thrown_only::simulate(world, now);
    }
}

/// One fixed step ending at physics time `now`: new bodies in, gone ones out, the statics
/// around them loaded, the scene stepped, poses written back.
pub fn simulate(world: &mut World, now: f32) {
    if !ensure_scene(world) {
        return;
    }
    let mut laps = step_times::Laps::start();
    wheel_ids::sync(world);
    laps.lap("wheel ids");
    buoyancy::pinned_wakes(world);
    buoyancy::server_wakes(world);
    boat::follow_bobbers(world);
    laps.lap("wakes");
    let awake = |b: &PhysxBody| matches!(b, PhysxBody::Pending { .. } | PhysxBody::Live { asleep: false, .. });
    if !world.query::<&PhysxBody>().iter(world).any(awake)
        && cars::wanted(world).is_empty()
        && rides::wanted(world).is_empty()
        && !resting::remove_gone_stirs(world)
    {
        cars::sync(world);
        rides::sync(world);
        entity_actors::sync_entities(world);
        laps.lap("idle");
        if let Some(mut s) = world.get_non_send_mut::<Scene>() {
            s.wheel_ids.step_done();
            let load = s.world.load();
        s.times.log(laps, load);
        }
        return;
    }
    bodies::remove_gone(world);
    cells::load_around_bodies(world);
    laps.lap("cells");
    bodies::adopt_saved(world);
    bodies::add_pending(world, now);
    laps.lap("bodies in");
    cars::sync(world);
    rides::sync(world);
    laps.lap("vehicles in");
    entity_actors::sync_entities(world);
    laps.lap("statics");
    cars::follow_transforms(world);
    tow_joints::sync(world);
    rides::follow_transforms(world);
    wheel_stand_ins::update(world, super::FIXED_DT);
    car_update::vehicle_updates(world, super::FIXED_DT);
    buoyancy_defs::vehicle_drag(world, now);
    buoyancy_cycle::cycle(world, now);
    crate::vehicle::crane_body::write_animator_nodes(world);
    laps.lap("vehicles");
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.touched_at_rest = None;
        s.world.step(super::FIXED_DT);
        ids::keep_apart(&mut s.world);
        s.wheel_ids.step_done();
    }
    laps.lap("PhysX");
    contact_trace::log_step(world, now);
    bodies::write_back(world, now);
    cars::write_back(world);
    crate::vehicle::crane_body::pose_bones(world);
    rides::write_back(world);
    laps.lap("poses");
    on_touches(world);
    let reports = world.get_non_send_mut::<Scene>().map(|mut s| s.world.reports()).unwrap_or_default();
    thrown::on_reports(world, &reports);
    sub_collision::on_reports(world, &reports, now);
    parachute::on_reports(world, &reports);
    impacts::on_reports(world, &reports, now);
    heli_collision::on_reports(world, &reports, now);
    horse_collision::on_reports(world, &reports, now);
    ground_collision::on_reports(world, &reports, now);
    player_boat_collision::on_reports(world, &reports);
    tow_joints::on_breaks(world);
    laps.lap("contacts");
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        let load = s.world.load();
        s.times.log(laps, load);
    }
}

/// port: EntityCollisionMessage.OnCollisionEnter — each pair of bodies that began touching calls
/// `OnCollision` on actor 0, then actor 1, each skipped once either is destroyed; on a dropped
/// item that is `merge::on_collision`. Off in a replay with pins (`merge::fire_pinned`).
#[crate::probe::hit]
fn on_touches(world: &mut World) {
    let Some(pairs) = world.get_non_send_mut::<Scene>().map(|mut s| s.world.touches()) else { return };
    if pairs.is_empty() || (crate::populate::pinned::active(world) && !super::merge::physx_drives_pinned()) {
        return;
    }
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let of: HashMap<u32, Entity> = q
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } => Some((id, e)),
            _ => None,
        })
        .collect();
    for (a, b) in pairs {
        let (Some(&a), Some(&b)) = (of.get(&a), of.get(&b)) else { continue };
        for (me, hit) in [(a, b), (b, a)] {
            if world.get_entity(me).is_ok() && world.get_entity(hit).is_ok() {
                super::merge::on_collision(world, me, hit);
            }
        }
    }
}

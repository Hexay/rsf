//! BradleyAPC (docs/server/BRADLEY.md): the road Bradley (`road`: `RuntimePath` from the nearest
//! road, `bradleyapc.spawnroadbradley`), path planning (`path`, `movement`), the AI's drive
//! decisions (`drive`), targeting (`targets`), turret aim (`turret`), guns (`guns`), damage and
//! death (`death`). The body is WheelCollider PhysX: the world check and replays pin vanilla's
//! poses (`pins`); live, the hull stays where it is.
// vanilla's `!(a > b)` comparisons keep their NaN behaviour
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod data;
mod death;
pub mod deploy;
mod drive;
pub mod dump;
mod guns;
mod hull;
mod movement;
pub mod path;
pub mod path_nodes_port;
pub mod pins;
pub mod road;
pub mod scientists;
pub mod spawner;
mod targets;
mod turret;
pub mod vector;
pub mod wheels_port;
mod zone;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use crate::entity::invoke_handler::{self, InvokeHandler};

pub use death::{hurt, hurt_or_die, on_attacked, on_died};
pub use drive::fixed_update;
pub use turret::late_update;

/// `BradleyAPC.TargetInfo`.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    pub entity: Entity,
    pub last_seen_time: f32,
    pub last_seen_position: PVec3,
    pub damage: f32,
}

/// BradleyAPC's runtime fields and the hull's pose and velocity (vanilla names in `dump`).
#[derive(Component, Debug, Clone)]
pub struct Bradley {
    pub pos: PVec3,
    pub rot: Quat,
    pub vel: PVec3,
    pub patrol: Option<Arc<path::RuntimePath>>,
    pub path: Vec<PVec3>,
    pub index: i32,
    pub looping: bool,
    pub destination: PVec3,
    pub final_destination: PVec3,
    pub throttle: f32,
    pub turning: f32,
    pub left: f32,
    pub right: f32,
    pub brake: bool,
    pub next_patrol_time: f32,
    pub next_engagement_path_time: f32,
    pub speed_zone_limit: f32,
    /// `TimeSince` starts (`timeSinceSeemingStuck`, `timeSinceStuckReverseStart`).
    pub stuck_since: f32,
    pub reverse_since: f32,
    pub aim: PVec3,
    pub desired_aim: PVec3,
    pub top_aim: PVec3,
    pub desired_top_aim: PVec3,
    pub main_gun_target: Option<Entity>,
    pub next_fire_time: f32,
    pub num_bursted: i32,
    pub next_coax_time: f32,
    pub num_coax_bursted: i32,
    pub next_top_turret_time: f32,
    pub scientists_to_spawn: i32,
    pub targets: Vec<Target>,
    pub last_late_update: f32,
    /// Local rotations of mainTurret, CannonPitch, coaxPitch, topTurretYaw, topTurretPitch.
    pub parts: [Quat; 5],
}

impl Bradley {
    fn new(world: &World, pos: PVec3, rot: Quat) -> Self {
        let d = world.resource::<data::BradleyData>();
        let now = crate::determinism::start::time(world);
        Self {
            pos,
            rot,
            vel: PVec3::ZERO,
            patrol: None,
            path: Vec::new(),
            index: -1,
            looping: d.b("pathLooping", true),
            destination: PVec3::ZERO,
            final_destination: PVec3::ZERO,
            throttle: d.f("throttle", 0.0),
            turning: d.f("turning", 0.0),
            left: d.f("leftThrottle", 0.0),
            right: d.f("rightThrottle", 0.0),
            brake: false,
            next_patrol_time: d.f("nextPatrolTime", 0.0),
            next_engagement_path_time: d.f("nextEngagementPathTime", 0.0),
            speed_zone_limit: d.f("currentSpeedZoneLimit", 0.0),
            stuck_since: now,
            reverse_since: now - f32::MAX,
            aim: d.v("turretAimVector"),
            desired_aim: d.v("desiredAimVector"),
            top_aim: d.v("topTurretAimVector"),
            desired_top_aim: d.v("desiredTopTurretAimVector"),
            main_gun_target: None,
            next_fire_time: d.f("nextFireTime", 10.0),
            num_bursted: 0,
            next_coax_time: d.f("nextCoaxTime", 0.0),
            num_coax_bursted: 0,
            next_top_turret_time: d.f("nextTopTurretTime", 0.3),
            scientists_to_spawn: d.i("ScientistSpawnCount", 4),
            targets: Vec::new(),
            last_late_update: 0.0,
            parts: [turret::part_rotation(d, "mainTurret"), turret::part_rotation(d, "CannonPitch"), turret::part_rotation(d, "coaxPitch"),
                turret::part_rotation(d, "topTurretYaw"), turret::part_rotation(d, "topTurretPitch")],
        }
    }
}

pub fn install(world: &mut World) {
    data::install(world);
    spawner::install(world);
}

/// port: BradleyAPC.ServerInit — `Initialize`, the target list (0 s / 2 s), visibilities
/// (0 s / 0.5 s) and building check (1 s / 5 s) invokes.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<Bradley>(e).is_some() {
        return;
    }
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let rot = crate::entity::bounds::rotation_of(world, e);
    let mut b = Bradley::new(world, pos, rot);
    initialize(world, e, &mut b);
    let crew = scientists::Crew::new(world);
    world.entity_mut(e).insert((b, crew));
    repeat(world, e, Timer::UpdateTargetList, 0.0, 2.0);
    repeat(world, e, Timer::UpdateTargetVisibilities, 0.0, 0.5);
    repeat(world, e, Timer::BuildingCheck, 1.0, 5.0);
}

/// port: BradleyAPC.Initialize — destination = final destination = position; a non-null
/// OnBradleyApcInitialize skips it. `centerOfMass`: no Rigidbody (`pins`).
#[crate::probe::hit(vector = vector::initialize)]
fn initialize(world: &mut World, e: Entity, b: &mut Bradley) {
    if crate::plugins::event_hooks::one(world, rsf_plugins::Hook::OnBradleyApcInitialize, e) {
        return;
    }
    b.destination = b.pos;
    b.final_destination = b.pos;
}

/// port: BradleyAPC.InstallPatrolPath
#[crate::probe::hit]
pub fn install_patrol_path(world: &mut World, e: Entity, path: path::RuntimePath) {
    with_bradley(world, e, |_, b| {
        b.patrol = Some(Arc::new(path));
        b.path.clear();
        b.index = -1;
    });
}

/// The Bradley's repeating invokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    UpdateTargetList,
    UpdateTargetVisibilities,
    BuildingCheck,
}

const ALL: [Timer; 3] = [Timer::UpdateTargetList, Timer::UpdateTargetVisibilities, Timer::BuildingCheck];

impl Timer {
    fn method(self) -> &'static str {
        match self {
            Self::UpdateTargetList => "BradleyAPC.UpdateTargetList",
            Self::UpdateTargetVisibilities => "BradleyAPC.UpdateTargetVisibilities",
            Self::BuildingCheck => "BradleyAPC.BuildingCheck",
        }
    }

    fn period(self) -> f32 {
        match self {
            Self::UpdateTargetList => 2.0,
            Self::UpdateTargetVisibilities => 0.5,
            Self::BuildingCheck => 5.0,
        }
    }
}

/// `InvokeRepeating`: lockstep's `InvokeHandler` when there is one, else `entity::invoke`
/// (re-armed by `run_timer`).
fn repeat(world: &mut World, e: Entity, t: Timer, initial: f32, period: f32) {
    if world.contains_resource::<InvokeHandler>() {
        return invoke_handler::invoke_randomized(world, e, t.method(), initial, period, 0.0);
    }
    crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::Event(super::Timer::Bradley(t)), initial);
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    run(world, e, t);
    if !world.contains_resource::<InvokeHandler>() && world.get::<Bradley>(e).is_some() {
        crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::Event(super::Timer::Bradley(t)), t.period());
    }
}

fn run(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::UpdateTargetList => {
            with_bradley(world, e, |w, b| targets::update_target_list(w, e, b));
        }
        Timer::UpdateTargetVisibilities => {
            with_bradley(world, e, |w, b| targets::update_target_visibilities(w, e, b));
        }
        Timer::BuildingCheck => death::building_check(world, e),
    }
}

/// The lockstep handler's run of a `BradleyAPC.*` invoke; false for other methods.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    ALL.into_iter().find(|t| t.method() == method).is_some_and(|t| {
        run(world, e, t);
        true
    })
}

/// `f` on the Bradley's state, written back after.
fn with_bradley<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut Bradley) -> R) -> Option<R> {
    let mut b = world.get::<Bradley>(e)?.clone();
    let r = f(world, &mut b);
    if world.get_entity(e).is_ok() && world.get::<Bradley>(e).is_some() {
        world.entity_mut(e).insert(b);
    }
    Some(r)
}

/// `BradleyAPC.Save` of a Bradley; nothing for anything else.
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if let Some(b) = world.get::<Bradley>(e) {
        save_bradley(b, msg);
    }
}

/// port: BradleyAPC.Save — the network `bradley` message (not to disk).
#[crate::probe::hit]
fn save_bradley(b: &Bradley, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let v = |p: PVec3| rsf_proto::generated::unityengine::Vector3 { x: p.x, y: p.y, z: p.z };
    msg.bradley = Some(Box::new(rsf_proto::generated::protobuf::BradleyAPC {
        engine_throttle: b.throttle,
        throttle_left: b.left,
        throttle_right: b.right,
        main_gun_vec: v(b.aim),
        top_turret_vec: v(b.top_aim),
        ..Default::default()
    }));
}

/// `rsf.call` on a Bradley: none yet.
pub fn scenario_call(_world: &mut World, _e: Entity, _method: &str, _args: &[String]) -> bool {
    false
}

pub(super) fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

pub(super) fn wide(v: f32) -> f64 {
    f64::from(v)
}

pub(super) const UP: PVec3 = v3(0.0, 1.0, 0.0);

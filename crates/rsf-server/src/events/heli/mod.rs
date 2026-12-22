//! The patrol helicopter (`PatrolHelicopter` + its `PatrolHelicopterAI`, docs/server/HELI.md):
//! spawned offshore by the `event_helicopter` event, flies a state machine over the monuments by
//! moving its transform directly each frame (no PhysX), retires after `lifetimeMinutes`.
//! Float maths follows Mono (wide within a statement, narrowed per store: `math::unity`).

mod anim;
pub mod convars;
pub mod data;
mod death;
pub mod dump;
mod flee;
pub(crate) mod flight;
mod frame;
mod guns;
mod hits;
pub mod init_port;
pub mod sync_vars_port;
pub mod parent;
pub(crate) mod places;
mod save;
mod states;
mod strafe;
pub(crate) mod targets;
mod vector;
pub mod water;
pub(crate) mod wreck;
mod zones;

pub use convars::Convars;
pub use death::hurt_generic;
pub use flee::clear_flares;
pub use hits::{hurt, on_attacked};
pub use parent::helis_of;
pub use save::save;
pub use frame::{fixed_update, update};

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

/// `PatrolHelicopterAI.aiState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Idle = 0,
    Move = 1,
    Orbit = 2,
    Strafe = 3,
    Patrol = 4,
    OrbitStrafe = 5,
    Flee = 7,
    Death = 8,
}

/// PatrolHelicopterAI's runtime fields (vanilla names in the dump: `events::heli::dump`).
#[derive(Component, Debug, Clone)]
#[component(on_despawn = crate::children::links::on_unlink::<PatrolHeli>)]
pub struct PatrolHeli {
    pub pos: PVec3,
    pub rot: Quat,
    pub state: State,
    pub interest_zone_origin: PVec3,
    pub destination: PVec3,
    pub has_interest_zone: bool,
    pub move_speed: f32,
    pub target_rotation: Quat,
    pub target_wind_vec: PVec3,
    pub target_throttle_speed: f32,
    pub throttle_speed: f32,
    pub max_rotation_speed: f32,
    pub rotation_speed: f32,
    pub aim_target: PVec3,
    pub movement_locking_aiming: bool,
    pub has_aim_target: bool,
    pub aim_door_side: bool,
    pub push_vec: PVec3,
    pub last_pos: PVec3,
    pub last_move_dir: PVec3,
    pub is_dead: bool,
    pub is_retiring: bool,
    pub spawn_time: f32,
    pub last_damage_time: f32,
    pub force_terrain_pushback: bool,
    pub restricted_patrol_size: bool,
    /// `timeSinceRestrictedPatrolSize`'s `Time.time` stamp.
    pub restricted_since: f32,
    pub death_timeout: f32,
    pub did_impact: bool,
    pub reached_spinout_location: bool,
    pub destination_min_dist: f32,
    pub current_orbit_distance: f32,
    pub current_orbit_time: f32,
    pub has_entered_orbit: bool,
    pub orbit_start_time: f32,
    pub max_orbit_duration: f32,
    pub breaking_orbit: bool,
    pub orbit_points_reached: i32,
    /// `_visitedMonuments`: indices into `HeliData::monuments`.
    pub visited: Vec<usize>,
    pub arrival_time: f32,
    pub left_tube_fired_last: bool,
    pub last_rocket_time: f32,
    pub num_rockets_left: i32,
    pub strafe_target_position: PVec3,
    pub strafe_target: Option<Entity>,
    pub cached_strafe_pos: PVec3,
    pub pass_napalm: bool,
    pub did_get_to_destination: bool,
    pub putting_distance: bool,
    pub get_out_of_strafe_distance: f32,
    pub use_napalm: bool,
    pub last_napalm_time: f32,
    pub last_strafe_time: f32,
    pub last_think_time: f32,
    /// `PatrolHelicopter.lastNetworkUpdate` (realtime).
    pub last_network_update: f32,
    pub spotlight_target: PVec3,
    pub anim: anim::Anim,
    /// `State_Death_Think` called `KillOfNaturalCauses` (run once the frame's state is stored).
    pub natural_death: bool,
    /// `_targetList`
    pub targets: Vec<targets::TargetInfo>,
    /// `leftGun`, `rightGun`
    pub guns: [guns::Gun; 2],
    pub zones: zones::Zones,
    pub weakspots: Vec<hits::Weakspot>,
    /// `fleeMapMarkerInstance`
    pub flee_marker: Option<Entity>,
    /// Under a `TriggerParent`'s host (`parent.rs`); `pos`/`rot` stay the world pose.
    pub parent: Option<parent::HeliParent>,
    /// The parent triggers the last physics step overlapped.
    pub parent_seen: Vec<(Entity, usize)>,
    /// `ServerInit` ran (`Awake` alone: created before `Spawn`, e.g. `heli.calltome`).
    pub spawned: bool,
}

impl PatrolHeli {
    pub fn new(pos: PVec3, now: f32, time: f32, max_rotation_speed: f32) -> Self {
        Self {
            pos,
            rot: Quat::IDENTITY,
            state: State::Idle,
            interest_zone_origin: PVec3::ZERO,
            destination: PVec3::ZERO,
            has_interest_zone: false,
            move_speed: 0.0,
            target_rotation: Quat::IDENTITY,
            target_wind_vec: PVec3::ZERO,
            target_throttle_speed: 0.0,
            throttle_speed: 0.0,
            max_rotation_speed,
            rotation_speed: 0.0,
            aim_target: PVec3::ZERO,
            movement_locking_aiming: false,
            has_aim_target: false,
            aim_door_side: false,
            push_vec: PVec3::ZERO,
            last_pos: pos,
            last_move_dir: PVec3::ZERO,
            is_dead: false,
            is_retiring: false,
            spawn_time: now,
            last_damage_time: 0.0,
            force_terrain_pushback: false,
            restricted_patrol_size: false,
            restricted_since: time,
            death_timeout: 0.0,
            did_impact: false,
            reached_spinout_location: false,
            destination_min_dist: 2.0,
            current_orbit_distance: 0.0,
            current_orbit_time: 0.0,
            has_entered_orbit: false,
            orbit_start_time: 0.0,
            max_orbit_duration: 30.0,
            breaking_orbit: false,
            orbit_points_reached: 0,
            visited: Vec::new(),
            arrival_time: 0.0,
            left_tube_fired_last: false,
            last_rocket_time: 0.0,
            num_rockets_left: 12,
            strafe_target_position: PVec3::ZERO,
            strafe_target: None,
            cached_strafe_pos: PVec3::ZERO,
            pass_napalm: false,
            did_get_to_destination: false,
            putting_distance: false,
            get_out_of_strafe_distance: 15.0,
            use_napalm: false,
            last_napalm_time: f32::NEG_INFINITY,
            last_strafe_time: f32::NEG_INFINITY,
            last_think_time: now,
            last_network_update: f32::NEG_INFINITY,
            spotlight_target: PVec3::ZERO,
            anim: anim::Anim { last_position: pos, rotor_pivot: Quat::IDENTITY, ..Default::default() },
            natural_death: false,
            targets: Vec::new(),
            guns: Default::default(),
            zones: Default::default(),
            weakspots: Vec::new(),
            flee_marker: None,
            parent: None,
            parent_seen: Vec::new(),
            spawned: false,
        }
    }
}

const UPDATE_WIND: &str = "PatrolHelicopterAI.UpdateWind";

pub(crate) use crate::sim::realtime;

pub fn install(world: &mut World) {
    data::install(world);
    world.init_resource::<Convars>();
}

/// port: PatrolHelicopter.ServerInit — `Awake` first unless a pre-`Spawn` caller ran it; then (no
/// interest zone) `SetInitialDestination(zero, 1.25)`, full throttle, patrol.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    match world.get::<PatrolHeli>(e).map(|h| h.spawned) {
        Some(true) => return,
        Some(false) => {}
        None => awake(world, e),
    }
    let awake = world.resource::<Convars>().lifetime_minutes != 0.0;
    let restored = world.contains_resource::<crate::stability::LoadingSave>();
    with_heli(world, e, |world, h| {
        h.spawned = true;
        if restored || !awake || h.has_interest_zone {
            return;
        }
        states::set_initial_destination(world, h, PVec3::ZERO, 1.25);
        h.target_throttle_speed = 1.0;
        states::exit_current_state(world, h);
        states::patrol_enter(world, h);
    });
    // the prefab's globalNetworkBehavior is MainIsland: vanilla's saves carry group 2 (patrolheli-guns vectors)
    crate::entity::groups::set_global_broadcast_in(world, e, crate::entity::visibility::MAIN_ISLAND_GROUP);
    crate::item_physics::net_position::start_with(world, e, crate::item_physics::net_position::RATE, false);
}

/// port: PatrolHelicopterAI.Awake — the wind invoke, `spawnTime`, `InitializeAI` (lifetime 0:
/// `DestroyMe` in 1 s instead); a restored heli's saved state (`Load`).
#[crate::probe::hit]
pub fn awake(world: &mut World, e: Entity) {
    // lifetime 0: Awake returns after DestroyMe, but Update still runs (unset spawnTime: it retires)
    let awake = world.resource::<Convars>().lifetime_minutes != 0.0;
    if !awake {
        crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::Event(super::Timer::HeliDestroy), 1.0);
    }
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let max_rot = world.resource::<data::HeliData>().params.max_rotation_speed;
    let spawn_time = if awake { realtime(world) } else { 0.0 };
    let mut h = PatrolHeli::new(pos, spawn_time, crate::determinism::start::time(world), max_rot);
    if awake {
        init_port::initialize_ai(world, &mut h);
    }
    h.weakspots = hits::weakspots(world, e);
    // vanilla never saves a heli: one restored from a save (the vector bench's live snapshots)
    // keeps its pose instead of flying in from the map edge
    let restored = world.contains_resource::<crate::stability::LoadingSave>();
    if restored {
        h.rot = crate::entity::bounds::rotation_of(world, e);
    }
    if let Some(r) = world.get::<crate::entity::saved::Restored>(e) {
        save::load(&mut h, &r.0);
        // the live rotor pivot a snapshot was taken with (Load leaves the transform to the scene)
        if let Some(m) = r.0.helicopter.as_deref().filter(|_| restored) {
            let t = rsf_physics::v3(m.tilt_rot.x, m.tilt_rot.y, m.tilt_rot.z);
            h.anim.rotor_pivot = crate::math::unity::transform::store(crate::math::unity::euler(t));
            h.anim.restored_tilt = Some((h.anim.rotor_pivot, t));
            // and its weakspots' health (Save writes it; the server's Load reads none)
            for (w, &health) in h.weakspots.iter_mut().zip(&m.weakspothealths) {
                w.health = health;
            }
        }
    }
    world.entity_mut(e).insert(h);
    if awake {
        let repeat = 1.0 / world.resource::<data::HeliData>().params.wind_frequency;
        crate::entity::invoke_handler::invoke_randomized(world, e, UPDATE_WIND, 0.0, repeat, 0.0);
    }
}

/// port: PatrolHelicopterAI.UpdateWind
#[crate::probe::hit]
pub fn update_wind(world: &mut World, e: Entity) {
    if world.get::<PatrolHeli>(e).is_none() {
        return;
    }
    let [x, y, z] = crate::rand::on_unit_sphere(world, UPDATE_WIND);
    if let Some(mut h) = world.get_mut::<PatrolHeli>(e) {
        h.target_wind_vec = v3(x, y, z);
    }
}

/// `f` on the heli's state, then its pose written back to the transform.
fn with_heli<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut PatrolHeli) -> R) -> Option<R> {
    let mut h = world.get::<PatrolHeli>(e)?.clone();
    let _host = crate::probe::host_scope(crate::probe::ent(world, e));
    let r = f(world, &mut h);
    flight::write_pose(world, e, &h);
    world.entity_mut(e).insert(h);
    Some(r)
}

/// `rsf.call` on a heli: `Hurt <amount> Generic none <useProtection>`, `SetInitialDestination
/// <x,y,z> [mapScaleDistance]`.
pub fn scenario_call(world: &mut World, e: Entity, method: &str, args: &[String]) -> bool {
    let arg = |i: usize| args.get(i).map_or("", String::as_str);
    match method {
        "Hurt" => arg(0).parse::<f32>().is_ok_and(|amount| hurt_generic(world, e, amount, arg(3).eq_ignore_ascii_case("true"))),
        "SetInitialDestination" => {
            let c: Vec<f32> = arg(0).split(',').filter_map(|x| x.parse().ok()).collect();
            let scale = arg(1).parse().unwrap_or(0.25);
            c.len() == 3 && with_heli(world, e, |w, h| states::set_initial_destination(w, h, v3(c[0], c[1], c[2]), scale)).is_some()
        }
        _ => false,
    }
}

/// port: PatrolHelicopterAI.DestroyMe
#[crate::probe::hit]
pub fn destroy_me(world: &mut World, e: Entity) {
    crate::entity::kill::kill(world, e);
}

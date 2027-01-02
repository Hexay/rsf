//! The cargo ship (`CargoShip`, docs/server/EVENTS.md § Cargo ship): spawned offshore by the
//! `event_cargoship` event, it walks `TerrainMeta.Path.OceanPatrolFar` backwards by moving its
//! transform each fixed step (no PhysX), docks once at each harbor, spawns its loot rounds and
//! egresses. Float maths follows Mono (wide within a statement, narrowed per store: `math::unity`).

mod convars;
pub mod crane;
pub mod data;
pub mod dump;
mod harbor;
pub mod harbor_proximity_port;
pub mod sub_entities_port;
mod loot;
mod movement;
pub mod of_map;
pub mod patrol;
mod save;
mod timers;
mod vector;

pub use convars::Convars;
pub use harbor::ocean_paths;
pub use movement::{fixed_update, write_pose};
pub use save::{load, save};
pub use timers::{Timer, run_method, run_timer};

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use crate::math::unity::transform::{inverse_transform_point, local, world_position};
use timers::{cancel, repeating, timer};

/// CargoShip's runtime fields (vanilla names in the dump: `events::cargo::dump`).
#[derive(Component, Debug, Clone)]
pub struct CargoShip {
    pub pos: PVec3,
    pub rot: Quat,
    pub target_node: i32,
    pub layout: u32,
    /// `currentHarborApproachNode`
    pub harbor_node: i32,
    pub harbor_index: i32,
    /// `isDoingHarborApproach`
    pub approaching: bool,
    pub dock_count: i32,
    pub look_ahead: bool,
    pub lifetime: f32,
    pub velocity: PVec3,
    pub throttle: f32,
    pub turn_speed: f32,
    pub turn_scale: f32,
    pub loot_rounds_passed: i32,
    pub horn_count: i32,
    pub radiation: f32,
    pub egressing: bool,
    pub last_speed: f32,
    /// `availableCrateSpawnIndices`
    pub crate_slots: Vec<usize>,
}

impl CargoShip {
    pub fn new(pos: PVec3, rot: Quat, layout: u32, slots: usize) -> Self {
        Self {
            pos,
            rot,
            target_node: -1,
            layout,
            harbor_node: 0,
            harbor_index: 0,
            approaching: false,
            dock_count: 0,
            look_ahead: false,
            lifetime: 0.0,
            velocity: PVec3::ZERO,
            throttle: 0.0,
            turn_speed: 0.0,
            turn_scale: 0.0,
            loot_rounds_passed: 0,
            horn_count: 0,
            radiation: 0.0,
            egressing: false,
            last_speed: 0.3,
            crate_slots: (0..slots).collect(),
        }
    }
}

pub fn install(world: &mut World) {
    crane::install(world);
    world.init_resource::<Convars>();
}

/// port: WaterLevel.GetWaterSurface (waves, volumes false) — the water map, raised
/// to the ocean (level 0) over Ocean | Oceanside topology.
#[crate::probe::hit]
pub fn water_surface(world: &World, p: PVec3) -> f32 {
    world.get_resource::<crate::world::layers::TerrainLayers>().map_or(0.0, |l| l.water_level(p.x, p.z))
}

/// port: CargoShip.TriggeredEventSpawn — before `Spawn`: offshore at the water surface; with the
/// event off, `DelayedDestroy` in 1 s. CalculateHarborApproachNodes is truth's (`data`).
#[crate::probe::hit]
pub fn triggered_event_spawn(world: &mut World, e: Entity) {
    if !super::is(world, e, "CargoShip") {
        return;
    }
    let mut p = super::heli::places::random_point_offshore(world);
    p.y = water_surface(world, p);
    if let Some(mut tf) = world.get_mut::<crate::entity::Transform>(e) {
        tf.position = p.into();
    }
    let c = *world.resource::<Convars>();
    if !c.event_enabled || c.event_duration_minutes == 0.0 {
        timer(world, e, Timer::DelayedDestroy, 1.0);
    }
}

/// port: CargoShip.Spawn (the layout draw)
/// port: CargoShip.ServerInit — FindInitialNode in 2 s, the
/// hull set on the water line, the crate slots, StartEgress when docking is done, the loot rounds.
/// SpawnSubEntities and CreateMapMarker are children.json's (the speaker wiring:
/// `sub_entities_port::link_speakers`). A saved ship (`Restored` with `cargoShip`) is `Load`ed after.
/// TODO(exact): `Invoke(DisableCollisionTest, 10f)` is not queued.
// TODO(exact): split Spawn/ServerInit (vanilla runs Spawn's layout draw first) once a regress entry spawns a ship
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<CargoShip>(e).is_some() {
        return;
    }
    harbor::calculate_harbor_approach_nodes(world);
    let saved = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.cargo_ship.as_deref().cloned());
    let loading = world.contains_resource::<crate::stability::LoadingSave>();
    let layouts = world.resource::<data::CargoData>().layouts;
    let layout = match &saved {
        Some(m) if loading => m.layout,
        _ => crate::rand::range_int(world, "CargoShip.Spawn", 0, layouts) as u32,
    };
    let groups = world.resource::<data::CargoData>().layout_groups(layout, world.resource::<crate::truth::StringPool>());
    crate::spawn_group::anchored::awake(world, e, groups);
    timer(world, e, Timer::FindInitialNode, 2.0);
    repeating(world, e, Timer::BuildingCheck, 1.0, 5.0);
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let rot = crate::entity::bounds::rotation_of(world, e);
    let root = local(pos, rot);
    let d = world.resource::<data::CargoData>();
    let chain: Vec<_> = std::iter::once(root).chain(d.water_line.iter().copied()).collect();
    let line = inverse_transform_point(&[root], world_position(&chain));
    let slots = d.crate_spawns.len();
    let surface = water_surface(world, pos);
    // gotcha: a live snapshot's hull is where the running ship was (harbor y, tilt), not the water line
    let live = saved.is_some() && loading && world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    let pos = if live { pos } else { v3(pos.x, surface - line.y, pos.z) };
    let s = CargoShip::new(pos, root.rotation, layout, slots);
    movement::write_pose(world, e, &s);
    if !loading && harbor::finished_docking(world, &s) {
        let at = loot::event_time_remaining(world, &s).max(120.0);
        timer(world, e, Timer::StartEgress, at);
    }
    world.entity_mut(e).insert(s);
    if !loading {
        let spacing = world.resource::<Convars>().loot_round_spacing_minutes;
        repeating(world, e, Timer::RespawnLoot, 10.0, (60.0 * f64::from(spacing)) as f32);
    }
    if let Some(m) = &saved {
        save::load(world, e, m);
    }
    let tick = world.resource::<crate::truth::Prefabs>().get(world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.prefab_id)).and_then(|p| p.position_tick);
    if let Some((rate, _)) = tick {
        // CargoShip.GetNetworkTime is Time.fixedTime, though its tick runs on Time.time
        crate::item_physics::net_position::start_with(world, e, rate, true);
    }
}

/// An invoke's action.
fn run(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::FindInitialNode => movement::find_initial_node(world, e),
        Timer::StartEgress => loot::start_egress(world, e),
        Timer::DelayedDestroy => crate::entity::kill::kill(world, e),
        Timer::RespawnLoot => loot::respawn_loot_tick(world, e),
        Timer::PlayHorn => harbor::play_horn(world, e),
        Timer::UpdateRadiation => loot::update_radiation(world, e),
        Timer::LeaveHarbor => harbor::leave_harbor(world, e),
        Timer::PreHarborLeaveHorn => harbor::play_horn(world, e),
        Timer::CraneCountdownDelay => crane::countdown_delay(world, e),
        Timer::CraneProcessMovement => crane::process_crane_movement(world, e),
        Timer::BuildingCheck => sub_entities_port::building_check(world, e),
    }
}

/// `f` on the ship's state, then its pose written back to the transform.
fn with_ship<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut CargoShip) -> R) -> Option<R> {
    let mut s = world.get::<CargoShip>(e)?.clone();
    let r = f(world, &mut s);
    if world.get_entity(e).is_ok() {
        movement::write_pose(world, e, &s);
        world.entity_mut(e).insert(s);
    }
    Some(r)
}

/// port: CargoShip.egress (`cargoship.egress`) — StartEgress on every ship not egressing.
#[crate::probe::hit]
pub fn egress_command(world: &mut World, _arg: &crate::console::Arg) -> String {
    let ships: Vec<Entity> = world.query::<(Entity, &CargoShip)>().iter(world).filter(|(_, s)| !s.egressing).map(|(e, _)| e).collect();
    for e in ships {
        loot::start_egress(world, e);
    }
    String::new()
}

/// `rsf.call` on a ship: `TriggeredEventSpawnDockingTest <harbor index>`.
pub fn scenario_call(world: &mut World, e: Entity, method: &str, args: &[String]) -> bool {
    match method {
        "TriggeredEventSpawnDockingTest" => args.first().and_then(|a| a.parse().ok()).is_some_and(|i| harbor::docking_test(world, e, i)),
        _ => false,
    }
}

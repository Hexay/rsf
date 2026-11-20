//! The deep sea once open (docs/server/EVENTS.md § Deep sea): the end of `OpenDeepSeaAsync`
//! (entrance and exit portals, billboards, the ghost ship crate, the wipe radiation volume, Open)
//! and the open branch of `ServerTick` (the `TimeToWipe` countdown, wipe steps, the radiation
//! phase). Closing: [`crate::deep_sea_close`]. Data = truth deepsea.json.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat as PQuat, Vec3 as PVec3, v3};

use crate::base::flags::{BUSY, OPEN, RESERVED1};
use crate::deep_sea_open::{Content, GHOST_SHIPS, OpenInfo};
use crate::deployable::ctx;
use crate::math::Vec3;
use crate::math::unity::{look_rotation, rotate};
use crate::rand;

/// `DeepSea.wipeRadiationPhaseDuration`, `hackablecrate_count` (server vars, default).
const WIPE_RADIATION_PHASE: f32 = 300.0;
const HACKABLE_CRATE_COUNT: usize = 1;
const BILLBOARDS: usize = 5;

/// One `WipeStep`: its `timeLeft` and floating-city alarm effect.
#[derive(Debug, Clone)]
struct WipeStep {
    time_left: f32,
    alarm: Option<String>,
}

/// deepsea.json's manager fields and ghost ships' crate points.
#[derive(Resource, Debug, Default, Clone)]
pub struct LifeDefs {
    billboard: String,
    main_billboard: String,
    steps: Vec<WipeStep>,
    curve: Vec<[f32; 4]>,
    /// Ghost ship prefab → its crate prefab and `crateSpawnPoints` (ship space).
    crates: HashMap<u32, (String, Vec<(PVec3, PQuat)>)>,
}

/// The open state: the next wipe step and the wipe volume's `RadiationAmountOverride` while
/// active (`None`: inactive).
#[derive(Component, Debug, Default, Clone)]
pub struct OpenState {
    next_step: usize,
    pub wipe_radiation: Option<f32>,
}

/// A spawned `IslandBillboard` (`ServerBillboards`).
#[derive(Component, Debug)]
pub struct Billboard;

pub fn load(world: &mut World, json: &serde_json::Value) {
    let s = |k: &str| json.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let f = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    let steps = json.get("wipeSteps").and_then(|a| a.as_array()).into_iter().flatten();
    let mut steps: Vec<WipeStep> = steps.map(|w| WipeStep { time_left: f(w, "timeLeft"), alarm: w.get("triggerFloatingCityAlarm").and_then(|b| b.as_bool()).unwrap_or(false).then(|| s_of(w, "alarmEffect")) }).collect();
    // ServerInit's sort, by timeLeft descending
    steps.sort_by(|a, b| b.time_left.total_cmp(&a.time_left));
    let curve = json.get("EndWipeRadiationCurve").and_then(|a| a.as_array()).into_iter().flatten();
    let curve = curve.map(|k| [0, 1, 2, 3].map(|i| k.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32)).collect();
    let mut crates = HashMap::new();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    for (ship, points) in json.get("crateSpawnPoints").and_then(|o| o.as_object()).into_iter().flatten() {
        let (Some(id), Some(path)) = (prefabs.id_of(ship), json["hackableLockedCratePrefabs"].get(ship).and_then(|p| p.as_str())) else { continue };
        let pose = |p: &serde_json::Value| (v3(f(&p["$position"], "x"), f(&p["$position"], "y"), f(&p["$position"], "z")), PQuat { x: f(&p["$rotation"], "x"), y: f(&p["$rotation"], "y"), z: f(&p["$rotation"], "z"), w: f(&p["$rotation"], "w") });
        crates.insert(id, (path.to_owned(), points.as_array().into_iter().flatten().map(pose).collect()));
    }
    world.insert_resource(LifeDefs { billboard: s("DeepSeaBillboardPrefab"), main_billboard: s("MainIslandBillboardPrefab"), steps, curve, crates });
}

fn s_of(v: &serde_json::Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned()
}

fn defs(world: &World) -> LifeDefs {
    world.get_resource::<LifeDefs>().cloned().unwrap_or_default()
}

/// `GetPortalDirection(direction)`: the cardinal's LookRotation.
fn portal_rotation(direction: i32) -> PQuat {
    let dir = match direction {
        1 => v3(0.0, 0.0, 1.0),
        2 => v3(1.0, 0.0, 0.0),
        3 => v3(0.0, 0.0, -1.0),
        _ => v3(-1.0, 0.0, 0.0),
    };
    look_rotation(dir, v3(0.0, 1.0, 0.0))
}

#[crate::probe::hit]
/// port: DeepSeaManager.OpenDeepSeaAsync after the nav meshes — ActivateEntrancePortal,
/// SpawnExitPortal, SpawnBillboards, SpawnGhostShipHackableCrate, CreateRadVolumes, Open, not
/// Busy, ResetWipeSteps, DoOpenNotification, PlanterBoxStatic.OnDeepSeaSpawned.
pub fn finish_open(world: &mut World, e: Entity) {
    let entrance = crate::deep_sea::entrance_direction(world, e);
    let exit = world.get::<OpenInfo>(e).map_or(0, |o| o.exit);
    let active = crate::deep_sea_portals::activate_entrance_portal(world, entrance);
    let manager = world.get::<crate::entity::Transform>(e).map_or(Vec3::new(0.0, 0.0, 0.0), |t| t.position);
    let exit_at = crate::deep_sea_portals::spawn_exit_portal(world, manager, exit);
    kill_all_billboards(world);
    if let Some((at, width)) = active {
        spawn_deep_sea_billboards(world, at.into(), width / 2.0, exit);
    }
    spawn_main_island_billboard(world, exit_at.into(), exit);
    network_trees_scale(world);
    spawn_ghost_ship_hackable_crate(world);
    crate::deep_sea_rad::create_rad_volumes(world, e);
    ctx::set(world, e, OPEN, true);
    ctx::set_local(world, e, BUSY, false);
    world.entity_mut(e).insert(OpenState::default());
    if let Some((at, _)) = active {
        world.entity_mut(e).insert(crate::deep_sea_portals::PortalEntrance(at));
    }
    do_open_notification(world, e);
    crate::farming::static_planter::on_deep_sea_spawned(world);
}

/// `WorldNotificationConfig.NotificationType.DeepSeaOpen`
const DEEP_SEA_OPEN: i32 = 5;

#[crate::probe::hit]
/// port: DeepSeaManager.DoOpenNotification — at `PortalEntranceTransform.position`.
fn do_open_notification(world: &mut World, e: Entity) {
    let Some(at) = world.get::<crate::deep_sea_portals::PortalEntrance>(e).map(|p| p.0) else { return };
    crate::events::schedule::send_world_notification(world, DEEP_SEA_OPEN, at);
}

#[crate::probe::hit]
/// port: DeepSeaManager.NetworkTreesScale — every TreeEntity in a deep-sea layer (5) cell
/// networks its scale from now on.
fn network_trees_scale(world: &mut World) {
    let cells = {
        let groups = world.resource::<crate::entity::groups::Groups>();
        world.get_resource::<crate::entity::visibility::VisibilityGrid>().map(|v| v.deep_sea_cells(groups.ids())).unwrap_or_default()
    };
    let groups = world.resource::<crate::entity::groups::Groups>();
    let index = &world.resource::<crate::entity::NetIndex>().0;
    let mut trees: Vec<Entity> = cells.iter().flat_map(|&g| groups.members(g)).filter_map(|id| index.get(id).copied()).collect();
    trees.retain(|&t| ctx::is(world, t, "TreeEntity"));
    trees.dedup();
    for t in trees {
        world.entity_mut(t).insert(crate::entity::bounds::NetworkEntityScale);
        ctx::update(world, t);
    }
}

fn spawn_billboard(world: &mut World, path: &str, at: PVec3, rot: PQuat) {
    let stored = crate::entity::bounds::StoredRotation::new(rot);
    if let Some(b) = crate::events::spawn_with(world, path, at.into(), |w, b| {
        if let Some(mut tf) = w.get_mut::<crate::entity::Transform>(b) {
            tf.rotation = stored.euler;
        }
        w.entity_mut(b).insert(stored);
    }) {
        world.entity_mut(b).insert(Billboard);
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.KillAllBillboards
pub fn kill_all_billboards(world: &mut World) {
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Billboard>>().iter(world).collect();
    for b in all {
        crate::entity::kill::kill(world, b);
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.SpawnDeepSeaBillboards — 2 km past the active entrance, each of five up
/// to 20 tries for a spot 250 m from the others (the last try otherwise).
fn spawn_deep_sea_billboards(world: &mut World, position: PVec3, extents_x: f32, exit: i32) {
    let rot = portal_rotation(exit);
    let (back, right, fwd) = (rotate(rot, v3(0.0, 0.0, -1.0)), rotate(rot, v3(1.0, 0.0, 0.0)), rotate(rot, v3(0.0, 0.0, 1.0)));
    let (a, b) = (extents_x * 0.3, extents_x * 0.2);
    let site = "DeepSeaManager.SpawnDeepSeaBillboards";
    let path = defs(world).billboard;
    let mut placed: Vec<PVec3> = Vec::new();
    for _ in 0..BILLBOARDS {
        let (mut chosen, mut last) = (PVec3::ZERO, PVec3::ZERO);
        for _ in 0..20 {
            let (n3, n4) = (rand::range(world, site, -a, a), rand::range(world, site, -b, b));
            last = position + back * 2000.0 + right * n3 + fwd * n4;
            if !placed.iter().any(|p| (*p - last).length() < 250.0) {
                chosen = last;
                break;
            }
        }
        if chosen == PVec3::ZERO {
            chosen = last;
        }
        placed.push(chosen);
        spawn_billboard(world, &path, chosen, rot);
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.SpawnMainIslandBillboard — 2 km in front of the exit portal.
fn spawn_main_island_billboard(world: &mut World, exit_at: PVec3, exit: i32) {
    let rot = portal_rotation(exit);
    let path = defs(world).main_billboard;
    spawn_billboard(world, &path, exit_at + rotate(rot, v3(0.0, 0.0, -1.0)) * -2000.0, rot);
}

#[crate::probe::hit]
/// port: DeepSeaManager.SpawnGhostShipHackableCrate — the ghost ships shuffled by a
/// `Range(0, 1000)` seed, the first's GhostShip.SpawnHackableLockedCrate: a random crate point,
/// the crate parented there keeping its world pose.
fn spawn_ghost_ship_hackable_crate(world: &mut World) {
    let mut ships: Vec<Entity> = world.get_resource::<Content>().map(|c| c.0[GHOST_SHIPS].clone()).unwrap_or_default();
    ships.retain(|&s| world.get_entity(s).is_ok());
    let n = HACKABLE_CRATE_COUNT.min(ships.len());
    if n == 0 {
        return;
    }
    let site = "DeepSeaManager.SpawnGhostShipHackableCrate";
    let seed = rand::range_int(world, site, 0, 1000) as u32;
    crate::combat::drop_container::shuffle(&mut ships, seed);
    let defs = defs(world);
    for &ship in &ships[..n] {
        let Some((path, points)) = world.get::<crate::entity::Networkable>(ship).and_then(|s| defs.crates.get(&s.prefab_id)).cloned() else { continue };
        if points.is_empty() {
            continue;
        }
        let (local_pos, local_rot) = points[rand::range_int(world, site, 0, points.len() as i32) as usize];
        let ship_pos: PVec3 = crate::entity::bounds::position(world, ship).unwrap_or_default();
        let ship_rot = crate::entity::bounds::rotation_of(world, ship);
        let (pos, rot) = (ship_pos + rotate(ship_rot, local_pos), crate::math::unity::mul(ship_rot, local_rot));
        let stored = crate::entity::bounds::StoredRotation::new(rot);
        let crate_ = crate::events::spawn_with(world, &path, pos.into(), |w, c| {
            if let Some(mut tf) = w.get_mut::<crate::entity::Transform>(c) {
                tf.rotation = stored.euler;
            }
            w.entity_mut(c).insert(stored);
        });
        if let Some(c) = crate_ {
            crate::children::parenting::set_parent(world, c, Some(ship), 0, true, false);
        }
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.ServerTick — the open branch: at 0 the close, else one second less,
/// the wipe steps, `Reserved1` in the radiation phase and the wipe volume's amount.
pub fn open_tick(world: &mut World, e: Entity) {
    if !ctx::has(world, e, OPEN) || ctx::has(world, e, BUSY) {
        return;
    }
    let t = crate::deep_sea::var(world, e, 0).map_or(0.0, f32::from_le_bytes);
    if t <= 0.0 {
        crate::deep_sea_close::close(world, e, false);
        return;
    }
    let t = t - 1.0;
    crate::deep_sea::set_time_to_wipe(world, e, t);
    process_wipe_steps(world, e, t);
    let phase = t <= WIPE_RADIATION_PHASE && t > 0.0;
    if ctx::has(world, e, RESERVED1) != phase {
        ctx::set(world, e, RESERVED1, phase);
    }
    let curve = defs(world).curve;
    let Some(mut s) = world.get_mut::<OpenState>(e) else { return };
    if phase {
        let time = 1.0 - (t / WIPE_RADIATION_PHASE).clamp(0.0, 1.0);
        s.wipe_radiation = Some(crate::math::mathf::lerp(0.0, 60.0, crate::math::curve::evaluate(&curve, time)));
    } else if t > WIPE_RADIATION_PHASE {
        s.wipe_radiation = None;
    }
    let w = s.wipe_radiation;
    crate::deep_sea_rad::set_wipe(world, e, w);
}

#[crate::probe::hit]
/// port: DeepSeaManager.ProcessWipeSteps — each reached step's toast to the
/// players inside (TODO: toasts) and the floating cities' alarm effect.
/// port: DeepSeaManager.OnWipeStepReached
fn process_wipe_steps(world: &mut World, e: Entity, t: f32) {
    let steps = defs(world).steps;
    let Some(mut next) = world.get::<OpenState>(e).map(|s| s.next_step) else { return };
    while let Some(step) = steps.get(next).filter(|s| t > 0.0 && t <= s.time_left) {
        if let Some(fx) = &step.alarm {
            let mut cities = world.get_resource::<Content>().map(|c| c.0[0].clone()).unwrap_or_default();
            cities.retain(|&c| world.get_entity(c).is_ok());
            for city in cities {
                crate::combat::effects::run_on(world, fx, city, 0, PVec3::ZERO, v3(0.0, 1.0, 0.0), 0, 0);
            }
        }
        next += 1;
    }
    if let Some(mut s) = world.get_mut::<OpenState>(e) {
        s.next_step = next;
    }
}

/// Mid-frame: the closing coroutine's due resume.
pub fn mid_frame(world: &mut World, e: Entity) {
    crate::deep_sea_close::mid_frame(world, e);
}

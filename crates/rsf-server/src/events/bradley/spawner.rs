//! The launch site's `BradleySpawner` (docs/server/BRADLEY.md § Launch site): truth bradley.json
//! `launchSite` (the world's spawner and its `BasePath`; null on worlds without a launch site).
//! Its `InvokeHandler` timers run on sim time.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use serde_json::Value;

use super::path::{Node, RuntimePath, SpeedZone};
use crate::events::heli::data::{bits, rot, vec};

/// A Bradley the launch site spawned (`RoadSpawned` false).
#[derive(Component, Debug, Clone, Copy)]
pub struct LaunchSpawned;

#[derive(Resource, Debug, Clone)]
pub struct LaunchSite {
    prefab: String,
    initial_spawn: bool,
    path: RuntimePath,
    spawned: Option<Entity>,
    pending_respawn: bool,
    started: bool,
    delayed_start: Option<f32>,
    next_check: Option<f32>,
    respawn_at: Option<f32>,
}

fn parse(v: &Value) -> Option<LaunchSite> {
    let nodes = v.get("nodes")?.as_array()?.iter().map(|n| {
        let linked = n.get("linked").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(|i| i as usize).collect();
        Some(Node { pos: vec(n.get("position")?)?, linked, straightaway: n.get("straightaway").and_then(Value::as_bool).unwrap_or(false) })
    });
    let zones = v.get("speedZones").and_then(Value::as_array).into_iter().flatten().map(|z| {
        let bounds = Bounds { center: vec(z.get("boundsCenter")?)?, extents: vec(z.get("boundsExtents")?)? };
        let obb = Obb::new(vec(z.get("position")?)?, vec(z.get("lossyScale")?)?, rot(z.get("rotation")?)?, bounds);
        Some(SpeedZone { bounds: obb, max: bits(z.get("maxVelocityPerSec")?)? })
    });
    let path = RuntimePath {
        nodes: nodes.collect::<Option<_>>()?,
        interest: v.get("interest")?.as_array()?.iter().map(vec).collect::<Option<_>>()?,
        speed_zones: zones.collect::<Option<_>>()?,
        base: true,
    };
    Some(LaunchSite {
        prefab: v.get("prefab")?.as_str()?.to_owned(),
        initial_spawn: v.get("initialSpawn").and_then(Value::as_bool).unwrap_or(false),
        path,
        spawned: None,
        pending_respawn: false,
        started: false,
        delayed_start: None,
        next_check: None,
        respawn_at: None,
    })
}

/// Startup: the spawner (none on worlds without the data); its `Start` runs on the first frame.
pub fn install(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("bradley.json");
    let json: Option<Value> = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(s) = json.as_ref().and_then(|j| j.get("launchSite")).and_then(parse) {
        world.insert_resource(s);
    }
}

/// port: BradleySpawner.Start — `DelayedStart` in 3 s.
#[crate::probe::hit]
fn start(s: &mut LaunchSite, now: f32) {
    s.started = true;
    s.delayed_start = Some(now + 3.0);
}

fn convar(world: &World, name: &str, default: f32) -> f32 {
    world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(name)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn enabled(world: &World) -> bool {
    let v = world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get("bradley.enabled"));
    v.is_none_or(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

/// Each frame in `InvokeHandler.LateUpdate`'s slot: the spawner's due invokes.
pub fn frame(world: &mut World) {
    // lockstep's `Time.time`; dues are f32 sums as InvokeHandler's (an f64 due fired a frame late)
    let now = crate::determinism::start::time(world);
    let Some(mut s) = world.get_resource_mut::<LaunchSite>() else { return };
    if !s.started {
        start(&mut s, now);
    }
    let s = world.resource::<LaunchSite>();
    let due = |t: Option<f32>| t.is_some_and(|t| t <= now);
    let (start, respawn, check) = (due(s.delayed_start), due(s.respawn_at), s.next_check.filter(|&t| due(Some(t))));
    if start {
        delayed_start(world, now);
    }
    if respawn {
        world.resource_mut::<LaunchSite>().respawn_at = None;
        do_respawn(world);
    }
    if let Some(due) = check {
        world.resource_mut::<LaunchSite>().next_check = Some(crate::entity::invoke_handler::reschedule(now, due, 5.0));
        check_if_respawn_needed(world, now);
    }
}

/// port: BradleySpawner.DelayedStart — `initialSpawn`'s spawn, then `CheckIfRespawnNeeded` every 5 s
/// from now.
#[crate::probe::hit]
fn delayed_start(world: &mut World, now: f32) {
    let mut s = world.resource_mut::<LaunchSite>();
    s.delayed_start = None;
    let initial = s.initial_spawn;
    if initial {
        do_respawn(world);
    }
    world.resource_mut::<LaunchSite>().next_check = Some(now);
}

/// port: BradleySpawner.CheckIfRespawnNeeded
#[crate::probe::hit]
fn check_if_respawn_needed(world: &mut World, now: f32) {
    let s = world.resource::<LaunchSite>();
    // a dead Bradley is killed in its death frame (`death.rs`)
    let alive = s.spawned.is_some_and(|e| world.get_entity(e).is_ok());
    if !s.pending_respawn && !alive {
        schedule_respawn(world, now);
    }
}

/// port: BradleySpawner.ScheduleRespawn — `Range(minutes - variance, minutes + variance)` minutes.
#[crate::probe::hit]
fn schedule_respawn(world: &mut World, now: f32) {
    let (m, v) = (convar(world, "bradley.respawndelayminutes", 60.0), convar(world, "bradley.respawndelayvariance", 1.0));
    let mins = crate::rand::range(world, "BradleySpawner.ScheduleRespawn", m - v, m + v);
    let mut s = world.resource_mut::<LaunchSite>();
    s.respawn_at = Some(now + mins * 60.0);
    s.pending_respawn = true;
}

/// port: BradleySpawner.DoRespawn
#[crate::probe::hit]
fn do_respawn(world: &mut World) {
    spawn_bradley(world);
    world.resource_mut::<LaunchSite>().pending_respawn = false;
}

/// port: BradleySpawner.SpawnBradley — at a random interest zone, `RoadSpawned` off, the path
/// installed.
#[crate::probe::hit]
fn spawn_bradley(world: &mut World) {
    let s = world.resource::<LaunchSite>();
    if s.spawned.is_some_and(|e| world.get_entity(e).is_ok()) {
        tracing::warn!("Bradley attempting to spawn but one already exists!");
        return;
    }
    if !enabled(world) {
        return;
    }
    let (prefab, path) = (s.prefab.clone(), s.path.clone());
    let i = crate::rand::range_int(world, "BradleySpawner.SpawnBradley", 0, path.interest.len() as i32);
    let at = path.interest[i as usize];
    let e = crate::events::spawn_with(world, &prefab, at.into(), |w, e| {
        w.entity_mut(e).insert(LaunchSpawned);
    });
    if let Some(e) = e {
        super::install_patrol_path(world, e, path);
        tracing::info!("BradleyAPC Spawned at :{at:?}");    }
    world.resource_mut::<LaunchSite>().spawned = e;
}

#[cfg(test)]
mod tests {
    #[test]
    fn launch_site_parses_links_and_speed_zones() {
        let h = |v: f32| format!("\"{:08x}\"", v.to_bits());
        let v3 = |x: f32, y: f32, z: f32| format!("[{},{},{}]", h(x), h(y), h(z));
        let text = format!(
            r#"{{"prefab":"p","initialSpawn":true,"interest":[{a}],"nodes":[{{"position":{a},"linked":[1]}},{{"position":{b},"linked":[0],"straightaway":true}}],
            "speedZones":[{{"position":{a},"lossyScale":{one},"rotation":[{z},{z},{z},{w}],"boundsCenter":{zero},"boundsExtents":{ext},"maxVelocityPerSec":{max}}}]}}"#,
            a = v3(10.0, 0.0, 0.0),
            b = v3(20.0, 0.0, 0.0),
            one = v3(1.0, 1.0, 1.0),
            zero = v3(0.0, 0.0, 0.0),
            ext = v3(5.0, 5.0, 5.0),
            z = h(0.0),
            w = h(1.0),
            max = h(3.0),
        );
        let s = super::parse(&serde_json::from_str(&text).unwrap()).unwrap();
        assert!(s.initial_spawn && s.path.base);
        assert_eq!(s.path.nodes[0].linked, vec![1]);
        assert!(s.path.nodes[1].straightaway);
        let z = &s.path.speed_zones[0];
        assert_eq!(z.max, 3.0);
        assert!(z.bounds.contains(rsf_physics::v3(12.0, 1.0, 0.0)));
        assert!(!z.bounds.contains(rsf_physics::v3(16.0, 0.0, 0.0)));
    }
}

//! Road Bradleys: `TerrainMeta.Path.Roads` (the `.map` paths whose name contains "Road", as
//! `PathInterpolator`s) and `BradleyAPC.SpawnRoadDrivingBradley` (+ its admin command).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::path::{Node, RuntimePath, distance};
use crate::math::unity::eq_v;

pub const PREFAB: &str = "assets/prefabs/npc/m2bradley/bradleyapc.prefab";

/// The `PathInterpolator` subset a road Bradley reads.
pub struct Road {
    pub points: Vec<PVec3>,
    /// `RecalculateLength`: Σ segment magnitudes.
    pub length: f32,
}

/// port: WorldSetup.InitCoroutine (`TerrainMeta.Path.Roads`: `World.GetPaths("Road")`)
#[crate::probe::hit]
pub fn roads(world: &World) -> Vec<Road> {
    let Some(info) = world.get_resource::<crate::world::WorldInfo>() else { return Vec::new() };
    info.paths
        .iter()
        .filter(|p| p.name.as_deref().is_some_and(|n| n.contains("Road")) && p.nodes.len() >= 2)
        .map(|p| {
            let points: Vec<PVec3> = p.nodes.iter().map(|n| v3(n.x, n.y, n.z)).collect();
            let length = points.windows(2).fold(0.0f32, |acc, w| acc + distance(w[1], w[0]));
            Road { points, length }
        })
        .collect()
}

/// port: BradleyAPC.SpawnRoadDrivingBradley (its RuntimePath part)
///
/// The road nearest `pos` (by its nearest point) as a `RuntimePath`: nodes 1 m over the points
/// linked prev↔next (a closed road drops its repeated end and links the ends), interest nodes at
/// the ends (open roads) and `clamp(ceil(Length/500), 1, 3)` (+1 closed) random points.
#[crate::probe::hit]
fn runtime_path(world: &mut World, pos: PVec3) -> Option<RuntimePath> {
    let roads = roads(world);
    let mut best: Option<&Road> = None;
    let mut best_d = f32::INFINITY;
    for r in &roads {
        let d = r.points.iter().fold(f32::INFINITY, |m, &p| m.min(distance(p, pos)));
        if d < best_d {
            best = Some(r);
            best_d = d;
        }
    }
    let road = best?;
    let up = v3(0.0, 1.0, 0.0);
    let (start, end) = (road.points[0], road.points[road.points.len() - 1]);
    let closed = eq_v(start, end);
    let n = if closed { road.points.len() - 1 } else { road.points.len() };
    let mut path = RuntimePath { nodes: road.points[..n].iter().map(|&p| Node { pos: p + up, ..Default::default() }).collect(), ..Default::default() };
    for i in 1..n {
        path.add_link(i, i - 1);
        path.add_link(i - 1, i);
    }
    if closed {
        path.add_link(0, n - 1);
        path.add_link(n - 1, 0);
    } else {
        path.interest.push(start + up);
        path.interest.push(end + up);
    }
    let count = crate::math::mathf::ceil_to_int(road.length / 500.0).clamp(1, 3) + i32::from(closed);
    for _ in 0..count {
        let i = crate::rand::range_int(world, "BradleyAPC.SpawnRoadDrivingBradley", 0, road.points.len() as i32);
        path.interest.push(road.points[i as usize] + up);
    }
    Some(path)
}

/// port: BradleyAPC.SpawnRoadDrivingBradley
#[crate::probe::hit]
pub fn spawn_road_driving_bradley(world: &mut World, pos: PVec3, rot: Quat) -> Option<Entity> {
    let path = runtime_path(world, pos)?;
    let e = crate::events::heli::wreck::spawn_rotated(world, PREFAB, pos, rot)?;
    super::install_patrol_path(world, e, path);
    Some(e)
}

/// `RoadBradleys.spawnedAPCs` (one `RoadBradleys` event per world: `event_roadbradley`).
#[derive(Resource, Debug, Default)]
pub struct RoadBradleys(pub Vec<Entity>);

/// port: RoadBradleys.RunEvent — up to `GetDesiredNumber` (`ceil(World.Size / 1000) × 2`) live
/// Bradleys, each at a random point of a random road. `StaticBradleyCount` gates only the
/// unported travelling vendor.
#[crate::probe::hit]
pub fn run_road_bradleys(world: &mut World) {
    let mut spawned = world.remove_resource::<RoadBradleys>().unwrap_or_default();
    spawned.0.retain(|&e| world.get_entity(e).is_ok());
    let size = world.get_resource::<crate::world::WorldInfo>().map_or(0, |w| w.size);
    let want = crate::math::mathf::ceil_to_int(size as f32 / 1000.0) * 2 - spawned.0.len() as i32;
    let roads = roads(world);
    if want > 0 && !roads.is_empty() {
        tracing::info!("[event] {PREFAB}");
        tracing::info!("Spawning :{want}Bradleys");
        for _ in 0..want {
            let road = &roads[crate::rand::range_int(world, "RoadBradleys.RunEvent", 0, roads.len() as i32) as usize];
            let at = road.points[crate::rand::range_int(world, "RoadBradleys.RunEvent", 0, road.points.len() as i32) as usize];
            match spawn_road_driving_bradley(world, at, Quat::IDENTITY) {
                Some(e) => spawned.0.push(e),
                None => tracing::info!("Failed to spawn bradley at: {}", rsf_vectors::cs_format::vector3([at.x, at.y, at.z])),
            }
        }
    }
    world.insert_resource(spawned);
}

fn parse_v3(s: &str) -> Option<PVec3> {
    let c: Vec<f32> = s.trim_matches(|c| c == '(' || c == ')').split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    (c.len() == 3).then(|| v3(c[0], c[1], c[2]))
}

/// port: BradleyAPC.svspawnroadbradley — `bradleyapc.spawnroadbradley <pos> <dir>`.
#[crate::probe::hit]
pub fn spawn_command(world: &mut World, arg: &crate::console::Arg) -> String {
    let pos = parse_v3(arg.args.get(0)).unwrap_or(PVec3::ZERO);
    let dir = parse_v3(arg.args.get(1)).unwrap_or(PVec3::ZERO);
    let rot = crate::math::unity::look_rotation(dir, v3(0.0, 1.0, 0.0));
    match spawn_road_driving_bradley(world, pos, rot) {
        Some(_) => "Spawned road-driving Bradley.".into(),
        None => "Failed to spawn road-driving Bradley.".into(),
    }
}

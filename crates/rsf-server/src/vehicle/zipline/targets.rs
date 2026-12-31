//! Where a zipline leads: the `ZiplineTarget`s its launch point finds, and the slack line to them.
//! The targets come from their prefabs (`ziplineprefabs.json`), placed by the loaded map and by each floating city.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, Obb, Quat, Vec3, Volume, quat, v3};
use rsf_unity::unity::transform::{Local, local, store, world_position, world_rotation};
use serde::Deserialize;

use super::with_y;
use crate::entity::bounds;
use crate::entity::net_cached::{key_cached, with_query};
use crate::math::unity::builtins::euler3 as euler;
use crate::math::unity::{add_v, distance_v, dot_v, lerp_v, normalized_v, rotate, scale_v, sub_v};
use crate::physics::game_port::line_of_sight_radius;
use crate::truth::Prefabs;
use crate::world::WorldInfo;

pub const FILE: &str = "ziplineprefabs.json";
const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);
const DOWN: Vec3 = v3(0.0, -1.0, 0.0);
pub const MASK: i32 = 1_084_293_377;
const MAX_ZIPLINE_LENGTH: f32 = 185.0;
const TESSELATION: u8 = 25;

#[derive(Deserialize)]
struct File {
    prefabs: HashMap<String, Vec<Row>>,
}

/// One `ZiplineTarget`; floats are bits, a chain link is position, rotation, scale.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    active: bool,
    chain: Vec<[String; 10]>,
    is_chain_point: bool,
    dot_min: String,
    dot_max: String,
    colliders: Vec<BoxRow>,
}

#[derive(Deserialize)]
struct BoxRow {
    size: [String; 3],
}

/// A `ZiplineTarget` in the world (its `Target` is itself on every prefab).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub position: Vec3,
    pub rotation: Quat,
    pub chain_point: bool,
    dot_min: f32,
    dot_max: f32,
    half: Vec3,
}

fn bits(s: &str) -> Option<f32> {
    u32::from_str_radix(s, 16).ok().map(f32::from_bits)
}

fn link(l: &[String; 10]) -> Option<Local> {
    let mut v = [0.0; 10];
    for (v, s) in v.iter_mut().zip(l) {
        *v = bits(s)?;
    }
    Some(Local { position: v3(v[0], v[1], v[2]), rotation: quat(v[3], v[4], v[5], v[6]), scale: v3(v[7], v[8], v[9]) })
}

impl Row {
    fn placed(&self, root: Local) -> Option<Target> {
        let below: Option<Vec<Local>> = self.chain.iter().skip(1).map(link).collect();
        let chain: Vec<Local> = std::iter::once(root).chain(below?).collect();
        let [x, y, z] = &self.colliders.first()?.size;
        Some(Target {
            position: world_position(&chain),
            rotation: world_rotation(&chain),
            chain_point: self.is_chain_point,
            dot_min: bits(&self.dot_min)?,
            dot_max: bits(&self.dot_max)?,
            half: scale_v(v3(bits(x)?, bits(y)?, bits(z)?), 0.5),
        })
    }
}

impl Target {
    pub fn forward(&self) -> Vec3 {
        rotate(self.rotation, FORWARD)
    }

    fn facing(&self, p: Vec3, level: f32) -> f32 {
        dot_v(normalized_v(sub_v(p, with_y(self.position, level))), self.forward())
    }

    /// port: ZiplineTarget.IsValidPosition
    #[crate::probe::hit]
    pub fn is_valid_position(&self, position: Vec3) -> bool {
        let d = self.facing(position, position.y);
        d >= self.dot_min && d <= self.dot_max
    }

    /// port: ZiplineTarget.IsValidChainPoint
    #[crate::probe::hit]
    pub fn is_valid_chain_point(&self, from: Vec3, to: Vec3) -> bool {
        let (a, b) = (self.facing(from, from.y), self.facing(to, from.y));
        if a > 0.0 && b > 0.0 || a < 0.0 && b < 0.0 {
            return false;
        }
        b.abs() >= self.dot_min && b.abs() <= self.dot_max
    }
}

#[derive(PartialEq)]
struct Key(Option<String>, Vec<(Entity, [u32; 7])>);

/// Every active target in the world: the map's in record order, then the floating cities'.
pub fn all(world: &mut World) -> std::sync::Arc<Vec<Target>> {
    let cities: Vec<(Entity, Vec3, Quat)> = with_query::<(Entity, &crate::entity::Networkable), (), _>(world, |q, w| {
        let prefabs = w.resource::<Prefabs>();
        let of: Vec<Entity> = q.iter(w).filter(|(_, n)| prefabs.get(n.prefab_id).is_some_and(|p| p.is("DeepSeaFloatingCity"))).map(|(e, _)| e).collect();
        of.into_iter().map(|e| (e, bounds::position(w, e).unwrap_or(Vec3::ZERO), bounds::rotation_of(w, e))).collect()
    });
    let pose = |&(e, p, q): &(Entity, Vec3, Quat)| (e, [p.x, p.y, p.z, q.x, q.y, q.z, q.w].map(f32::to_bits));
    let key = Key(world.get_resource::<WorldInfo>().map(|w| w.checksum.clone()), cities.iter().map(pose).collect());
    key_cached(world, key, |w| gather(w, &cities))
}

fn gather(world: &World, cities: &[(Entity, Vec3, Quat)]) -> Vec<Target> {
    let path = world.resource::<crate::config::ServerConfig>().truth.join(FILE);
    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<File>(&t).map_err(|e| e.to_string()));
    let file = match read {
        Ok(f) => f,
        Err(e) => {
            tracing::error!("ziplines lead nowhere: {}: {e}", path.display());
            return Vec::new();
        }
    };
    let pool = world.resource::<crate::truth::StringPool>();
    let mut out = Vec::new();
    let mut place = |path: &str, root: Local| {
        let rows = file.prefabs.get(&path.to_ascii_lowercase()).into_iter().flatten();
        out.extend(rows.filter(|r| r.active).filter_map(|r| r.placed(root)));
    };
    for p in world.get_resource::<WorldInfo>().iter().flat_map(|w| &w.prefabs) {
        let mut root = local(v3(p.position.x, p.position.y, p.position.z), store(euler(p.rotation.x, p.rotation.y, p.rotation.z)));
        root.scale = v3(p.scale.x, p.scale.y, p.scale.z);
        place(pool.name(p.id), root);
    }
    for &(e, at, turn) in cities {
        if let Some(info) = crate::deployable::ctx::prefab(world, e) {
            place(&info.path, local(at, turn));
        }
    }
    out
}

/// port: ZiplineLaunchPoint.FindZiplineTarget — a launch point's way: its target, chain points before it.
/// TODO(exact): PhysX's order of the overlap, which decides between several valid chain points (the last wins).
#[crate::probe::hit]
pub fn find_zipline_target(world: &mut World, position: Vec3, forward: Vec3, slack: f32) -> Vec<Vec3> {
    let every = all(world);
    let sphere = Volume::Sphere { center: add_v(position, scale_v(forward, MAX_ZIPLINE_LENGTH)), radius: MAX_ZIPLINE_LENGTH };
    let near: Vec<&Target> = every.iter().filter(|t| Geom::Box(Obb { center: t.position, rotation: t.rotation, half: t.half }).overlaps(&sphere)).collect();
    let sees = |from: Vec3, to: Vec3| check_line_of_sight(world, from, to, slack);
    let score = |length: f32, t: &Target| {
        let ahead = dot_v(normalized_v(sub_v(with_y(t.position, position.y), position)), forward);
        let faced = dot_v(normalized_v(sub_v(position, with_y(t.position, position.y))), t.forward());
        (ahead, (f64::from(length) * f64::from(ahead) * f64::from(faced)) as f32)
    };
    let (mut best, mut found) = (f32::MIN, Vec::new());
    for item in near.iter().filter(|t| !t.chain_point) {
        let to = item.position;
        let length = (f64::from(distance_v(position, to)) + (f64::from(to.y) - f64::from(position.y))) as f32;
        let (ahead, points) = score(length, item);
        let fits = ahead > 0.2 && item.is_valid_position(position) && position.y + 3.0 > to.y && length > 10.0 && points > best;
        if !fits {
            continue;
        }
        if sees(position, to) {
            (best, found) = (points, vec![to]);
            continue;
        }
        for (i, second) in near.iter().enumerate().filter(|(_, t)| t.chain_point && t.is_valid_chain_point(position, to)) {
            let (_, points) = score(length, second);
            if !sees(position, second.position) {
                continue;
            }
            if sees(second.position, to) {
                (best, found) = (points, vec![second.position, to]);
                continue;
            }
            for (_, third) in near.iter().enumerate().filter(|&(k, t)| k != i && t.is_valid_chain_point(second.position, to)) {
                if sees(second.position, third.position) && sees(third.position, to) {
                    (best, found) = (points, vec![second.position, third.position, to]);
                }
            }
        }
    }
    found
}

/// port: ZiplineLaunchPoint.CheckLineOfSight
#[crate::probe::hit]
fn check_line_of_sight(world: &World, from: Vec3, to: Vec3, slack: f32) -> bool {
    let mid = sub_v(calculate_line_mid_point(from, to, slack), scale_v(Vec3::UP, 0.75));
    let clear = |a, b| line_of_sight_radius(world, a, b, MASK, 0.5, 2.0, 2.0, None);
    clear(from, to) && clear(from, mid) && clear(mid, to)
}

/// port: ZiplineLaunchPoint.CalculateLineMidPoint
#[crate::probe::hit]
fn calculate_line_mid_point(start: Vec3, end: Vec3, slack: f32) -> Vec3 {
    let mid = lerp_v(start, end, 0.5);
    v3(mid.x, mid.y - slack, mid.z)
}

/// port: ZiplineLaunchPoint.CalculateZiplinePoints
#[crate::probe::hit]
pub fn calculate_zipline_points(departure: Vec3, targets: &[Vec3], slack: f32) -> Vec<Vec3> {
    let positions: Vec<Vec3> = std::iter::once(departure).chain(targets.iter().copied()).collect();
    apply_line_slack(&positions, slack, TESSELATION)
}

/// port: Bezier.ApplyLineSlack(Vector3[],Single[],List,Int32,Transform) — one slack for every stretch, no transform.
/// Gotcha, for all of ziplines: Mono evaluates an expression in double and rounds at the store.
#[crate::probe::hit]
fn apply_line_slack(positions: &[Vec3], slack: f32, tesselation: u8) -> Vec<Vec3> {
    let Some(&last) = positions.last().filter(|_| positions.len() > 1) else { return Vec::new() };
    if slack <= 0.0 {
        return positions.to_vec();
    }
    let step = 1.0 / f32::from(tesselation);
    let mut out = Vec::new();
    for w in positions.windows(2) {
        let (from, to) = (w[0], w[1]);
        let low = add_v(lerp_v(from, to, 0.5), scale_v(DOWN, slack));
        out.push(from);
        for k in 0..tesselation {
            let t = (f64::from(f32::from(k) * step) * f64::from(0.8f32) + f64::from(0.1f32)) as f32;
            out.push(lerp_v(lerp_v(from, low, t), lerp_v(low, to, t), t));
        }
    }
    out.push(last);
    out
}

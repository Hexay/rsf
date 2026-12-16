//! Where the patrol heli goes: its offshore spawn, patrol destinations (random map points or the
//! next unvisited monument), ground-relative heights, and the monument crash-site queries.

use bevy_ecs::prelude::*;
use rsf_physics::layers::{bit, layer};
use rsf_physics::{Vec3 as PVec3, v3};

use super::PatrolHeli;
use super::data::HeliData;
use super::flight::distance_2d;
use crate::math::mathf;
use crate::math::unity;

const GENERATE: &str = "PatrolHelicopterAI.GenerateRandomDestination";
const MAP_POSITION: &str = "PatrolHelicopterAI.GetRandomMapPosition";
const APPROPRIATE: &str = "PatrolHelicopterAI.GetAppropriatePosition";
const OFFSET: &str = "PatrolHelicopterAI.GetRandomOffset";
const PATROL: &str = "PatrolHelicopterAI.GetRandomPatrolDestination";
/// `TransformUtil.GetGroundInfo`'s mask in GenerateRandomDestination/State_Death_Enter.
const GROUND_MASK: i32 = 1235288065;

fn world_size(world: &World) -> f32 {
    world.resource::<crate::world::WorldInfo>().height.size()
}

fn height(world: &World, p: PVec3) -> f32 {
    world.resource::<crate::world::WorldInfo>().height.height(p.x, p.z)
}

/// `PointEntity<DeepSeaManager>.ServerInstance != null`. Gotcha: ours has the manager only from a
/// restored save, vanilla always (`deepsea.enabled` defaults on; the off switch isn't ported).
const DEEP_SEA_EXISTS: bool = true;

/// port: TerrainMeta.RandomPointOffshore(bool,bool) (avoidDeepSeaPortal: false, avoidDeepSea: true) — a
/// point 100 m inside the world edge on a random side (not the deep sea's west).
#[crate::probe::hit]
pub fn random_point_offshore(world: &mut World) -> PVec3 {
    const SITE: &str = "TerrainMeta.RandomPointOffshore";
    let num = crate::rand::range(world, SITE, -1.0, 1.0);
    let s = world_size(world);
    let e = mathf::min(s, 4000.0) - 100.0;
    // CardinalDirection North, East, South, West
    let sides = if DEEP_SEA_EXISTS { 3 } else { 4 };
    // the census sees the generic ListEx.GetRandom inlined into its caller
    let side = crate::rand::range_int(world, SITE, 0, sides);
    match side {
        3 => v3(-e, 0.0, num * e),
        1 => v3(e, 0.0, num * e),
        2 => v3(num * e, 0.0, -e),
        _ => v3(num * e, 0.0, e),
    }
}

/// port: TransformUtil.GetGroundInfo(Vector3,RaycastHit&,Single,LayerMask,Transform) — the hit
/// point; no `ignoreTransform`.
#[crate::probe::hit]
pub fn ground_hit(world: &World, mut start: PVec3, range: f32, mask: i32) -> Option<PVec3> {
    start.y += 0.25;
    let phys = world.get_resource::<crate::physics::Physics>()?;
    phys.game().trace(start, v3(0.0, -1.0, 0.0), 0.0, range + 0.25, mask, None).map(|h| h.point)
}

/// A monument's spot 45 m over its ground (GenerateRandomDestination) / `extra` over it.
pub fn over_monument(world: &World, m: PVec3, extra: f32) -> PVec3 {
    let mut v = m;
    v.y = height(world, v) + 200.0;
    if let Some(p) = ground_hit(world, v, 300.0, GROUND_MASK) {
        v.y = p.y;
    }
    v.y += extra;
    v
}

/// port: PatrolHelicopterAI.GetRandomMapPosition
/// inlines: TerrainMeta.get_Size
#[crate::probe::hit(host = true)]
fn random_map_position(world: &mut World) -> PVec3 {
    let x = world_size(world);
    let [rx, _, rz] = crate::rand::vector3_range(world, MAP_POSITION, -0.7, 0.7);
    let r = unity::normalized_v(v3(rx, 0.0, rz));
    let k = x * crate::rand::range(world, MAP_POSITION, 0.0, 0.75);
    let r = r * k;
    v3(r.x, 50.0, r.z)
}

/// port: PatrolHelicopterAI.GenerateRandomDestination — 40 % (always when forced) the first
/// unvisited non-safe-zone monument (none visited: a random one of 5 tries), else a map point.
#[crate::probe::hit]
pub fn generate_random_destination(world: &mut World, h: &mut PatrolHeli, force_monument: bool) -> PVec3 {
    let flag = crate::rand::range(world, GENERATE, 0.0, 1.0) >= 0.6 || force_monument;
    let mons = world.resource::<HeliData>().monuments.clone();
    if !flag || mons.is_empty() {
        return random_map_position(world);
    }
    let mut pick = None;
    if !h.visited.is_empty() {
        pick = (0..mons.len()).find(|i| !mons[*i].safe_zone && !h.visited.contains(i));
    }
    if pick.is_none() {
        h.visited.clear();
        for _ in 0..5 {
            let i = crate::rand::range_int(world, GENERATE, 0, mons.len() as i32) as usize;
            pick = Some(i);
            if !mons[i].safe_zone {
                break;
            }
        }
    }
    let i = pick.unwrap_or(0);
    h.visited.push(i);
    over_monument(world, mons[i].position, 45.0)
}

/// port: PatrolHelicopterAI.FindValidDestination — the first of 5 outside every no-go zone, else
/// a monument (the no-go zones cleared when it is in one too).
#[crate::probe::hit]
fn find_valid_destination(world: &mut World, h: &mut PatrolHeli) -> PVec3 {
    for _ in 0..5 {
        let v = generate_random_destination(world, h, false);
        if !super::zones::in_no_go(h, v) {
            return v;
        }
    }
    let v = generate_random_destination(world, h, true);
    if super::zones::in_no_go(h, v) {
        h.zones.no_go.clear();
    }
    v
}

/// port: PatrolHelicopterAI.GetRandomPatrolDestination — after a flee, 65–130 m toward it.
#[crate::probe::hit]
pub fn random_patrol_destination(world: &mut World, h: &mut PatrolHeli) -> PVec3 {
    let v = find_valid_destination(world, h);
    if !h.restricted_patrol_size {
        return v;
    }
    let mut n = unity::normalized_v(v - h.pos);
    n.y = 0.0;
    let r = h.pos + n * crate::rand::range(world, PATROL, 65.0, 130.0);
    v3(r.x, 50.0, r.z)
}

/// port: PatrolHelicopterAI.GetAppropriatePosition — a 5 m sphere down from 100 m above onto
/// terrain/world/construction/water, then a random height.
#[crate::probe::hit(host = true)]
pub fn appropriate_position(world: &mut World, mut origin: PVec3, min_height: f32, max_height: f32) -> PVec3 {
    let mask = bit(layer::TERRAIN) | bit(layer::WORLD) | bit(layer::CONSTRUCTION) | bit(layer::WATER);
    let hit = world.get_resource::<crate::physics::Physics>().and_then(|ph| {
        let filter = rsf_physics::QueryFilter::mask(mask);
        ph.world.spherecast(origin + v3(0.0, 100.0, 0.0), v3(0.0, -1.0, 0.0), 5.0, 195.0, &filter)
    });
    if let Some(hit) = hit {
        origin = hit.point;
    }
    origin.y += crate::rand::range(world, APPROPRIATE, min_height, max_height);
    origin
}

/// port: PatrolHelicopterAI.GetRandomOffset — a flat random direction, `min..max` out.
#[crate::probe::hit(host = true)]
pub fn random_offset(world: &mut World, origin: PVec3, min_range: f32, max_range: f32, min_h: f32, max_h: f32) -> PVec3 {
    let [x, _, z] = crate::rand::on_unit_sphere(world, OFFSET);
    let dir = unity::normalized_v(v3(x, 0.0, z));
    let max_range = mathf::max(min_range, max_range);
    let at = origin + dir * crate::rand::range(world, OFFSET, min_range, max_range);
    appropriate_position(world, at, min_h, max_h)
}

/// port: PatrolHelicopterAI.GetCloseMonument(float,Vector3) — the crash site whose bounds edge is nearest
/// (and within `max`).
#[crate::probe::hit]
pub fn close_monument(world: &World, pos: PVec3, max: f32) -> Option<PVec3> {
    let mut best = (f32::MAX, None);
    for m in world.resource::<HeliData>().monuments.iter().filter(|m| !m.safe_zone && m.crash_site) {
        let num = mathf::max(0.0, distance_2d(pos, m.position) - m.widest * 0.5);
        if num < best.0 && num <= max {
            best = (num, Some(m.position));
        }
    }
    best.1
}

/// port: PatrolHelicopterAI.IsInsideMonument — within 1.1 × a crash site's widest bound.
#[crate::probe::hit]
pub fn inside_monument(world: &World, pos: PVec3) -> bool {
    world.resource::<HeliData>().monuments.iter().filter(|m| !m.safe_zone && m.crash_site).any(|m| {
        let w = f64::from(m.widest);
        distance_2d(pos, m.position) <= (w + w * f64::from(0.1f32)) as f32
    })
}

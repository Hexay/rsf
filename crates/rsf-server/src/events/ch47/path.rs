//! CH47PathFinder: the next patrol point — an unvisited monument (not a cave, well, Tier0 or safe
//! zone), 30 m above the ground under a 20 m sphere.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use crate::events::heli::data::HeliData;
use crate::events::heli::flight::distance_2d;

const SITE: &str = "CH47PathFinder.GetRandomPatrolPoint";
const VALID: &str = "CH47PathFinder.GetRandomValidMonumentInfo";
/// MonumentType Cave, WaterWell; MonumentTier Tier0.
const CAVE: i64 = 0;
const WATER_WELL: i64 = 6;
const TIER0: i64 = 1;

/// port: CH47PathFinder.GetRandomPatrolPoint
#[crate::probe::hit]
pub fn random_patrol_point(world: &mut World, visited: &mut Vec<PVec3>) -> PVec3 {
    let monuments: Vec<_> = world.get_resource::<HeliData>().map(|d| d.monuments.clone()).unwrap_or_default();
    let mut chosen = None;
    if !monuments.is_empty() {
        let open: Vec<PVec3> = monuments
            .iter()
            .filter(|m| !(m.kind == CAVE || m.kind == WATER_WELL || m.tier == TIER0 || m.safe_zone || m.tier & TIER0 > 0))
            .filter(|m| !visited.iter().any(|&v| distance_2d(m.position, v) < 100.0))
            .map(|m| m.position)
            .collect();
        if !open.is_empty() {
            chosen = Some(open[crate::rand::range_int(world, SITE, 0, open.len() as i32) as usize]);
        }
        if chosen.is_none() {
            visited.clear();
            let n = monuments.len() as i32;
            let start = crate::rand::range_int(world, VALID, 0, n);
            chosen = (0..n).map(|i| monuments[((i + start) % n) as usize].clone())
                .find(|m| m.kind != CAVE && m.kind != WATER_WELL && m.tier != TIER0 && !m.safe_zone)
                .map(|m| m.position);
        }
    }
    let mut p = match chosen {
        Some(p) => {
            visited.push(p);
            p
        }
        None => {
            let size = world.resource::<crate::world::WorldInfo>().height.size();
            let r = [0; 3].map(|_| crate::rand::range(world, SITE, -1.0, 1.0));
            let flat = crate::math::unity::normalized_v(v3(r[0], 0.0, r[2]));
            let mut z = flat * (size * crate::rand::range(world, SITE, 0.0, 0.75));
            z.y = 30.0;
            z
        }
    };
    let surface = super::water_or_terrain_surface(world, p);
    let filter = rsf_physics::QueryFilter::mask(1218511105);
    let hit = world.get_resource::<crate::physics::Physics>().and_then(|ph| ph.world.spherecast(p + v3(0.0, 200.0, 0.0), v3(0.0, -1.0, 0.0), 20.0, 300.0, &filter));
    let num = hit.map_or(surface, |h| crate::math::mathf::max(h.point.y, surface));
    p.y = num + 30.0;
    p
}

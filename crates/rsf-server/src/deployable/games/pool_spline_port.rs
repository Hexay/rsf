//! `Pooltable`'s walking spline (worldsplines.json `Shared/WalkingSpline`): where a seated player's
//! mountable stands around the table, and the walk-clipping checks.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3, v3};

use super::pool_physics_port::Engine;
use super::pool_table_port::PooltableParams;
use crate::math::mathf;
use crate::math::unity::{self, transform};
use crate::math::unity::transform::Local;
use crate::truth::trains::SplineData;
use crate::truth::world_splines::PrefabSpline;
use crate::vehicle::engine::world_spline_port::get_point_cubic_hermite;

/// `Pooltable.WalkCheckMask`
const WALK_CHECK_MASK: i32 = 1_235_298_561;
const WALK_CHECK_SCAN_STEP: f32 = 0.25;

/// The table's transform and its spline's, root first.
pub struct TableFrame<'a> {
    pub table: [Local; 1],
    pub spline_chain: Vec<Local>,
    pub spline: &'a PrefabSpline,
}

impl<'a> TableFrame<'a> {
    pub fn new(world: &World, e: Entity, spline: &'a PrefabSpline) -> Self {
        let (pos, rot) = crate::entity::bounds::world_frame(world, e);
        let table = [transform::local(pos, rot)];
        let spline_chain = table.iter().chain(spline.chain.iter().skip(1)).copied().collect();
        TableFrame { table, spline_chain, spline }
    }

    fn data(&self) -> &SplineData {
        &self.spline.data
    }
}

/// port: Pooltable.SoftPositive
#[crate::probe::hit]
pub fn soft_positive(t: f32) -> f32 {
    (t + mathf::sqrt(t * t + 0.0225)) * 0.5
}

/// port: Pooltable.PullAxisTowardBound
#[crate::probe::hit]
pub fn pull_axis_toward_bound(v: f32, half_extent: f32, closeness: f32) -> f32 {
    v - (soft_positive(v - half_extent) - soft_positive(-half_extent - v)) * closeness
}

/// port: WorldSplineData.GetClosestDistance — the nearest LUT point, then 5 halving refinements.
#[crate::probe::hit]
pub fn get_closest_distance(d: &SplineData, lut_interval: f32, local_point: Vec3) -> f32 {
    let mut best = f32::MAX;
    let mut dist = 0.0;
    for p in d.lut.iter().flatten() {
        let sq = unity::sqr_magnitude(unity::sub_v(p.1, local_point));
        if sq < best {
            best = sq;
            dist = p.0;
        }
    }
    let mut step = lut_interval;
    for _ in 0..5 {
        step *= 0.5;
        let lo = mathf::max(dist - step, 0.0);
        let hi = mathf::min(dist + step, d.length);
        let sq_lo = unity::sqr_magnitude(unity::sub_v(get_point_cubic_hermite(d, lo), local_point));
        let sq_hi = unity::sqr_magnitude(unity::sub_v(get_point_cubic_hermite(d, hi), local_point));
        if sq_lo < best {
            best = sq_lo;
            dist = lo;
        } else if sq_hi < best {
            best = sq_hi;
            dist = hi;
        }
    }
    dist
}

/// port: WorldSpline.GetClosestPointWorld(Vector3, out Single) — the distance only.
#[crate::probe::hit]
pub fn get_closest_distance_world(f: &TableFrame, world_point: Vec3) -> f32 {
    let local = transform::inverse_transform_point(&f.spline_chain, world_point);
    get_closest_distance(f.data(), f.spline.lut_interval, local)
}

/// port: WorldSpline.GetPointCubicHermiteWorld(Single)
#[crate::probe::hit]
pub fn get_point_cubic_hermite_world(f: &TableFrame, distance: f32) -> Vec3 {
    transform::transform_point(&f.spline_chain, get_point_cubic_hermite(f.data(), distance))
}

/// port: Pooltable.PullSplinePointTowardTable — x and z in table space eased toward the cloth.
#[crate::probe::hit]
pub fn pull_spline_point_toward_table(p: &PooltableParams, f: &TableFrame, world_pos: Vec3) -> Vec3 {
    if p.spline_table_closeness <= 0.0 {
        return world_pos;
    }
    let mut l = transform::inverse_transform_point(&f.table, world_pos);
    l.x = pull_axis_toward_bound(l.x, p.table_width * 0.5, p.spline_table_closeness);
    l.z = pull_axis_toward_bound(l.z, p.table_height * 0.5, p.spline_table_closeness);
    transform::transform_point(&f.table, l)
}

/// port: Pooltable.GetDirToCueBall — flat, the table's forward when on top of it.
#[crate::probe::hit]
pub fn get_dir_to_cue_ball(engine: &Engine, f: &TableFrame, pos: Vec3) -> Vec3 {
    let b = engine.balls[0].position;
    let mut v = unity::sub_v(transform::transform_point(&f.table, v3(b.x, 0.0, b.y)), pos);
    v.y = 0.0;
    if unity::sqr_magnitude(v) <= mathf::EPSILON {
        return unity::rotate(f.table[0].rotation, v3(0.0, 0.0, 1.0));
    }
    let mut n = unity::normalized_v(v);
    n.y = 0.0;
    n
}

/// port: Pooltable.TryGetSplinePose — the pulled spline point, looking at the cue ball.
#[crate::probe::hit]
pub fn try_get_spline_pose(p: &PooltableParams, engine: Option<&Engine>, f: &TableFrame, distance: f32) -> Option<(Vec3, Quat)> {
    let engine = engine.filter(|e| e.is_ready() && !e.balls.is_empty())?;
    let pos = pull_spline_point_toward_table(p, f, get_point_cubic_hermite_world(f, distance));
    Some((pos, crate::math::unity::builtins::look_rotation_fwd(get_dir_to_cue_ball(engine, f, pos))))
}

/// port: Pooltable.IsWalkPoseBlocked — any non-entity collider, or another root's entity, in the
/// body box (`walkAreaCheck`, mask `WalkCheckMask`).
#[crate::probe::hit]
pub fn is_walk_pose_blocked(world: &World, table: Entity, p: &PooltableParams, pos: Vec3, rot: Quat) -> bool {
    if !p.run_walk_clipping_checks {
        return false;
    }
    let obb = Obb::new(pos, Vec3::ONE, rot, Bounds { center: p.walk_center, extents: p.walk_extents });
    let mut hits = Vec::new();
    crate::physics::game_port::overlap_obb(world, obb, &mut hits, WALK_CHECK_MASK, crate::physics::game_port::TriggerInteraction::UseGlobal);
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return false };
    let root = crate::entity::networkable_port::get_root_parent_entity(world, table);
    hits.into_iter().any(|c| {
        let owner = phys.world.describe(c).map(|(_, o)| o).filter(|o| *o != 0);
        match owner.and_then(|o| crate::building::vis::entity_of(world, o)) {
            None => true,
            Some(e) => crate::entity::networkable_port::get_root_parent_entity(world, e) != root,
        }
    })
}

/// port: Pooltable.TryFindFreeSplineDistance — `preferred` when free, else the nearest free
/// 0.25 m step either way (ahead first); none: false.
#[crate::probe::hit]
pub fn try_find_free_spline_distance(world: &World, table: Entity, p: &PooltableParams, engine: Option<&Engine>, f: &TableFrame, preferred: f32) -> Option<f32> {
    if !p.run_walk_clipping_checks {
        return Some(preferred);
    }
    let len = f.data().length;
    if len <= 0.0 {
        return Some(preferred);
    }
    let free = |d: f32| try_get_spline_pose(p, engine, f, d).is_some_and(|(pos, rot)| !is_walk_pose_blocked(world, table, p, pos, rot));
    if free(preferred) {
        return Some(preferred);
    }
    let steps = mathf::ceil_to_int(len * 0.5 / WALK_CHECK_SCAN_STEP);
    for i in 1..=steps {
        let off = i as f32 * WALK_CHECK_SCAN_STEP;
        for d in [mathf::repeat(preferred + off, len), mathf::repeat(preferred - off, len)] {
            if free(d) {
                return Some(d);
            }
        }
    }
    None
}

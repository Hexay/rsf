//! `TerrainMeta.Path.OceanPatrolFar` worked out from the map alone: a ring of points drawn in towards the island until
//! something stands within 200 m, then simplified.

use rsf_physics::layers::layer;
use rsf_physics::{ColliderRef, Hit, Obb, PhysicsWorld, Quat, QueryFilter, Vec3, Volume, v3};

use crate::math::mathf;
use crate::math::unity::{add_v, distance_v, eq_v, normalized_v, scale_v, sub_v};

/// WorldSetup's `GenerateOceanPatrolPath(200f)`.
const FROM_SHORE: f32 = 200.0;
/// `ai.ocean_patrol_path_iterations`
const ITERATIONS: usize = 100_000;
const MASK: i32 = 1_084_293_377;
const SWEEP_RADIUS: f32 = 3.0;
const SPACING: f32 = 30.0;
const STEP: f32 = 4.0;
const LONGEST_GAP: f32 = 200.0;
const DIRECTIONS: usize = 16;
const SIMPLIFY: f32 = 5.0;
const DEGREES: f32 = std::f32::consts::PI / 180.0;

/// `new Vector3(Mathf.Sin(a), 0, Mathf.Cos(a))` at `i` of `n` turns.
fn on_circle(i: usize, n: usize) -> Vec3 {
    let degrees = (f64::from(i as f32) / f64::from(n as f32) * 360.0) as f32;
    let a = (f64::from(degrees) * f64::from(DEGREES)) as f32;
    v3(mathf::sin(a), 0.0, mathf::cos(a))
}

/// The direction to the centre and the place one step that way.
fn step(at: Vec3) -> (Vec3, Vec3) {
    let inwards = normalized_v(sub_v(Vec3::ZERO, at));
    (inwards, add_v(at, scale_v(inwards, STEP)))
}

struct Sweeps<B> {
    directions: Vec<Vec3>,
    blocks: B,
}

impl<B: Fn(Vec3, Vec3) -> bool + Sync> Sweeps<B> {
    fn free(&self, at: Vec3) -> bool {
        let (inwards, next) = step(at);
        let direction = |d: &Vec3| {
            let to = add_v(next, *d);
            if eq_v(to, Vec3::ZERO) { inwards } else { normalized_v(sub_v(to, next)) }
        };
        !self.directions.iter().any(|d| (self.blocks)(at, direction(d)))
    }

    /// The steps from `at` to where a sweep stops it; `None`: not before the centre.
    fn steps(&self, mut at: Vec3, size: f32) -> Option<usize> {
        (0..mathf::ceil_to_int(size / STEP) as usize).find(|_| {
            let free = self.free(at);
            at = step(at).1;
            !free
        })
    }

    /// [`Self::steps`] of every point, on all cores.
    fn all_steps(&self, ring: &[Vec3], size: f32) -> Vec<Option<usize>> {
        let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let mut out = vec![None; ring.len()];
        std::thread::scope(|s| {
            let shares: Vec<_> = (0..workers).map(|w| s.spawn(move || ring.iter().skip(w).step_by(workers).map(|&p| self.steps(p, size)).collect::<Vec<_>>())).collect();
            for (w, share) in shares.into_iter().enumerate() {
                let share = share.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
                out.iter_mut().skip(w).step_by(workers).zip(share).for_each(|(o, steps)| *o = steps);
            }
        });
        out
    }
}

/// port: BaseBoat.GenerateOceanPatrolPath — `blocks(origin, direction)`: a sweep from there finds the shore or a
/// monument that is no oil rig. `None` when the points still move after the last round. A point never leaves its line
/// to the centre, its neighbours only make it wait: the sweeps run ahead of the rounds.
#[crate::probe::hit]
pub fn generate_ocean_patrol_path(size: f32, blocks: impl Fn(Vec3, Vec3) -> bool + Sync) -> Option<Vec<Vec3>> {
    let around = (f64::from(size) * 2.0 * f64::from(std::f32::consts::PI)) as f32;
    let n = mathf::ceil_to_int((f64::from(around) / f64::from(SPACING)) as f32) as usize;
    let mut list: Vec<Vec3> = (0..n).map(|i| scale_v(on_circle(i, n), size)).collect();
    let sweeps = Sweeps { directions: (0..DIRECTIONS).map(|l| normalized_v(on_circle(l, DIRECTIONS))).collect(), blocks };
    let stops = sweeps.all_steps(&list, size);
    if stops.iter().all(Option::is_none) {
        // no land at all: vanilla's points pass the centre and move to the last round
        return None;
    }
    let mut taken = vec![0; n];
    let mut moving = true;
    for _ in 0..ITERATIONS {
        if !moving {
            break;
        }
        moving = false;
        for k in 0..n {
            let next = step(list[k]).1;
            let (before, after) = (list[(k + n - 1) % n], list[(k + 1) % n]);
            if distance_v(next, after) > LONGEST_GAP || distance_v(next, before) > LONGEST_GAP {
                continue;
            }
            if stops[k].map_or_else(|| sweeps.free(list[k]), |stop| taken[k] < stop) {
                moving = true;
                list[k] = next;
                taken[k] += 1;
            }
        }
    }
    (!moving).then(|| simplify(&list, SIMPLIFY).into_iter().map(|i| list[i]).collect())
}

/// port: LineUtility.Simplify(List`1,float,List`1) — the indices kept: Douglas–Peucker, both ends always.
#[crate::probe::hit]
pub fn simplify(points: &[Vec3], tolerance: f32) -> Vec<usize> {
    let Some(last) = points.len().checked_sub(1) else { return Vec::new() };
    let mut keep = vec![false; points.len()];
    (keep[0], keep[last]) = (true, true);
    let mut spans = vec![(0, last)];
    while let Some((a, b)) = spans.pop() {
        let mut farthest = (0.0, a);
        for (i, &p) in points.iter().enumerate().take(b).skip(a + 1) {
            let d = from_segment(p, points[a], points[b]);
            if d > farthest.0 {
                farthest = (d, i);
            }
        }
        if farthest.0 > tolerance {
            keep[farthest.1] = true;
            spans.extend([(a, farthest.1), (farthest.1, b)]);
        }
    }
    (0..points.len()).filter(|&i| keep[i]).collect()
}

fn from_segment(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let (along, to) = (b - a, p - a);
    let length = along.dot(along);
    let t = if length > 0.0 { (to.dot(along) / length).clamp(0.0, 1.0) } else { 0.0 };
    let off = to - along * t;
    off.dot(off).sqrt()
}

/// port: ColliderEx.GetMonument(Collider,bool) — whether it is an oil rig (`MonumentInfo.IsOilRig`), for a map
/// placement's collider; `rig(placement)`: what an `autoFindMonument` tag finds.
#[crate::probe::hit]
fn is_on_oil_rig(physics: &PhysicsWorld, hit: &Hit, rig: impl Fn(u32) -> bool) -> bool {
    let bounds = match hit.collider {
        ColliderRef::Static(i) => physics.static_collider(i).map(|c| c.geom.aabb()),
        ColliderRef::Trigger(t) => physics.trigger(t).map(|c| c.geom.aabb()),
        _ => None,
    };
    let Some(bounds) = bounds else { return false };
    let volume = Volume::Box(Obb { center: bounds.center(), rotation: Quat::IDENTITY, half: bounds.extent() * 0.5 });
    physics.prevent_building(&volume).last().is_some_and(|t| {
        if t.monument.is_empty() { rig(t.placement) } else { t.monument.to_lowercase().contains("oil rig") }
    })
}

/// The path around `physics`' map placements; `rig`: whether placement `i` is an oil rig.
pub fn around(physics: &PhysicsWorld, size: f32, rig: impl Fn(u32) -> bool + Sync) -> Option<Vec<Vec3>> {
    let filter = QueryFilter::mask(MASK).with_triggers();
    generate_ocean_patrol_path(size, |origin, direction| {
        physics
            .spherecast(origin, direction, SWEEP_RADIUS, FROM_SHORE, &filter)
            .is_some_and(|hit| hit.layer == layer::TERRAIN || !is_on_oil_rig(physics, &hit, &rig))
    })
}

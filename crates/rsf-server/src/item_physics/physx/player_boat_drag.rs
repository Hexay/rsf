//! `PlayerBoat.DragByAngle.Init`: how much hull a boat shows in each of eight directions, by sphere casts over a plane
//! before it, as a damping per direction of travel (`rsf_vehicle::player_boat::drag::get_drag` reads it).
//! TODO(exact): the table is 4 to 5 ulps off along the captured boat (test `a_boats_hull_drags_as_vanillas_did`); each cast keeps at most 24 hits, `GamePhysics.VerifySpheres`.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb, rotate_managed};
use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::arr::{arr, cross, dot, normalized, vec3};
use rsf_unity::mathf::{inverse_lerp_exact, lerp_exact};

use crate::children::parenting::local_pose_of;
use crate::math::unity::builtins::euler3;

/// `BakeDragAngles`' `angleIncrements`.
const ANGLE_INCREMENTS: i32 = 45;
const CASTS: usize = 16;
/// Layer 27, the building blocks'.
const HULL_MASK: i32 = 134_217_728;
/// `DragByAngle_MinDrag` / `MaxDrag` / `MinContrib` / `MaxContrib` / `Exponent` (server vars, defaults).
const DRAG: (f32, f32) = (0.65, 2.2);
const CONTRIB: (f32, f32) = (5.0, 50.0);
const EXPONENT: f32 = 0.4;

/// port: Bounds.Encapsulate(Vector3)
#[crate::probe::hit]
fn encapsulate(b: &mut Bounds, p: Vec3) {
    let (min, max) = ((b.center - b.extents).min(p), (b.center + b.extents).max(p));
    let extents = (max - min) * 0.5;
    *b = Bounds { center: min + extents, extents };
}

/// port: OBB.BoundsEncapsulate
#[crate::probe::hit]
fn bounds_encapsulate(o: &Obb, b: &mut Bounds) {
    let (x, y, z) = (o.right * o.extents.x, o.up * o.extents.y, o.forward * o.extents.z);
    for up in [y, -y] {
        for side in [x, -x] {
            encapsulate(b, o.position + up + side + z);
            encapsulate(b, o.position + up + side - z);
        }
    }
}

/// The hulls' box in the boat's frame; `None` without a hull.
fn hull_bounds(world: &World, hulls: &[Entity]) -> Option<Bounds> {
    let own = |e: Entity| Some((local_pose_of(world, e)?, crate::deployable::ctx::prefab(world, e)?.bounds?));
    let (&first, rest) = hulls.split_first()?;
    let ((at, _), b) = own(first)?;
    let mut all = Bounds::from_size(at, b.extents * 2.0);
    for ((at, q), b) in rest.iter().filter_map(|&e| own(e)) {
        bounds_encapsulate(&Obb::new(at, Vec3::ONE, q, b), &mut all);
    }
    Some(all)
}

fn flat(v: Vec3) -> [f32; 3] {
    normalized([v.x, 0.0, v.z])
}

fn extent_in_dir_xz(o: &Obb, dir: Vec3) -> f32 {
    let along = |axis: Vec3, extent: f32| f64::from(dot(arr(dir), flat(axis)).abs()) * f64::from(extent);
    (along(o.right, o.extents.x) + along(o.forward, o.extents.z)) as f32
}

/// The box's least and greatest reach along `side`.
fn reach(o: &Obb, side: [f32; 3]) -> (f32, f32) {
    let signs = [-1.0f32, 1.0];
    let corners = signs.into_iter().flat_map(|x| signs.into_iter().flat_map(move |y| signs.map(|z| v3(x, y, z))));
    corners.fold((f32::MAX, f32::MIN), |(lo, hi), c| {
        let corner = o.position + rotate_managed(o.rotation, c.mul_elem(o.extents)) - o.position;
        let d = dot(arr(corner), side);
        (if d < lo { d } else { lo }, if d > hi { d } else { hi })
    })
}

/// port: PlayerBoat.DragByAngle.Init — the table and its angle step; `None` without a hull. `boat` stands at `at`, `q`.
#[crate::probe::hit]
pub(super) fn bake(world: &World, boat: Entity, at: Vec3, q: Quat) -> Option<(Vec<f32>, i32)> {
    let is_hull = |&e: &Entity| crate::deployable::ctx::prefab(world, e).and_then(|p| p.fields.base.boat_block).is_some_and(|b| b.hull);
    let hulls: Vec<Entity> = super::player_boat::children(world, boat).iter().copied().filter(is_hull).collect();
    let o = Obb::new(at, Vec3::ONE, q, hull_bounds(world, &hulls)?);
    let forward = rotate_managed(q, v3(0.0, 0.0, 1.0));
    let owners: Vec<u64> = hulls.iter().map(|&h| crate::deployable::ctx::net_id(world, h)).collect();
    let table = (0..360 / ANGLE_INCREMENTS).map(|i| {
        let toward = -rotate_managed(euler3(0.0, (i * ANGLE_INCREMENTS) as f32, 0.0), forward);
        let away = (f64::from(extent_in_dir_xz(&o, -toward)) + 5.0) as f32;
        let off = (-toward) * away;
        let start = o.position + v3(off.x, o.position.y, off.z);
        drag_from_hits(world, &o, &owners, start, normalized(arr(toward)))
    });
    Some((table.collect(), ANGLE_INCREMENTS))
}

/// port: PlayerBoat.DragByAngle.SchedulePlaneProjection, then GetDragFromHits: each cast's nearest hull adds how
/// squarely it faces the plane (`normal`).
#[crate::probe::hit]
fn drag_from_hits(world: &World, o: &Obb, hulls: &[u64], start: Vec3, normal: [f32; 3]) -> f32 {
    let side = normalized(cross([0.0, 1.0, 0.0], normal));
    let (lo, hi) = reach(o, side);
    let step = (hi - lo) / CASTS as f32;
    let far = o.extents.x.max(o.extents.y).max(o.extents.z) * 3.0;
    let (mut sum, mut along) = (0.0f32, lo);
    for _ in 0..CASTS {
        if along > hi {
            break;
        }
        let mut hits = Vec::new();
        crate::physics::game_port::trace_all(world, start + vec3(side) * along, vec3(normal), step * 0.5, far, HULL_MASK, None, &mut hits);
        if let Some(hit) = hits.iter().find(|h| hulls.contains(&h.owner)) {
            sum += dot(arr(hit.normal), normal.map(|x| -x)) * step;
        }
        along += step;
    }
    let share = inverse_lerp_exact(CONTRIB.0, CONTRIB.1, sum);
    lerp_exact(DRAG.0, DRAG.1, f64::from(share).powf(f64::from(EXPONENT)) as f32)
}

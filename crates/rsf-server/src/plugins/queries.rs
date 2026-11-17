//! A plugin's `Physics.*` and `NavMesh.SamplePosition` (`rsf_plugins::PhysicsQuery`, `NavHit`)
//! over the server's physics world and Gen2 navmesh.

use bevy_ecs::prelude::*;
use rsf_physics::{ColliderRef, Hit, Obb, PhysicsWorld, QueryFilter, Volume, quat, v3};
use rsf_plugins::{COLLIDER_ENTITY, COLLIDER_STATIC, COLLIDER_TERRAIN, COLLIDER_WATER, NavHit, PhysicsHit, PhysicsKind, PhysicsQuery};

pub(super) fn physics(world: &World, q: &PhysicsQuery, out: &mut Vec<PhysicsHit>) {
    let (Some(phys), Some(kind)) = (world.get_resource::<crate::physics::Physics>(), PhysicsKind::from_u8(q.kind)) else { return };
    let w = &*phys.world;
    let filter = QueryFilter::mask(q.mask);
    let [o, d] = [q.origin, q.dir].map(|a| v3(a[0], a[1], a[2]));
    let radius = if kind == PhysicsKind::Ray { 0.0 } else { q.radius };
    if kind.is_cast() {
        let mut hits = Vec::new();
        if q.all != 0 {
            if radius == 0.0 {
                w.raycast_all(o, d, q.max, &filter, &mut hits);
            } else {
                w.spherecast_all(o, d, radius, q.max, &filter, &mut hits);
            }
        } else {
            hits.extend(if radius == 0.0 { w.raycast(o, d, q.max, &filter) } else { w.spherecast(o, d, radius, q.max, &filter) });
        }
        out.extend(hits.iter().map(cast_hit));
        return;
    }
    let volume = match kind {
        PhysicsKind::Capsule => Volume::Capsule { a: o, b: d, radius },
        PhysicsKind::Box => Volume::Box(Obb { center: o, half: d, rotation: quat(q.rot[0], q.rot[1], q.rot[2], q.rot[3]) }),
        _ => Volume::Sphere { center: o, radius },
    };
    let mut found = Vec::new();
    if q.all != 0 {
        w.overlap(&volume, &filter, &mut found);
    } else if w.check(&volume, &filter) {
        // `Check*` only needs to know; an unnamed terrain hit stands for any.
        found.push(ColliderRef::Terrain);
    }
    out.extend(found.into_iter().map(|c| overlap_hit(w, c)));
}

fn collider(c: ColliderRef, owner: u64) -> (u8, u64) {
    match c {
        _ if owner != 0 => (COLLIDER_ENTITY, owner),
        ColliderRef::Terrain => (COLLIDER_TERRAIN, 0),
        ColliderRef::Static(i) => (COLLIDER_STATIC, i.into()),
        ColliderRef::Dynamic(_) | ColliderRef::Trigger(_) => (COLLIDER_STATIC, u64::MAX),
        ColliderRef::Water => (COLLIDER_WATER, 0),
    }
}

fn cast_hit(h: &Hit) -> PhysicsHit {
    let (kind, id) = collider(h.collider, h.owner);
    PhysicsHit {
        point: [h.point.x, h.point.y, h.point.z],
        normal: [h.normal.x, h.normal.y, h.normal.z],
        distance: h.distance,
        triangle: h.triangle.map_or(-1, |t| t as i32),
        layer: h.layer.into(),
        collider: kind,
        id,
    }
}

fn overlap_hit(w: &PhysicsWorld, c: ColliderRef) -> PhysicsHit {
    let (layer, owner) = w.describe(c).unwrap_or_default();
    let (kind, id) = collider(c, owner);
    PhysicsHit { triangle: -1, layer: layer.into(), collider: kind, id, ..Default::default() }
}

/// Unity's sphere of `max_distance` around `pos`, sampled as the Gen2 navmesh's box of that
/// half-extent and then clipped to the sphere.
pub(super) fn nav_sample(world: &mut World, pos: [f32; 3], max_distance: f32) -> Option<NavHit> {
    let mut ai = world.get_resource_mut::<crate::animal::brain::Ai>()?;
    let nav = ai.bypass_change_detection().nav.as_mut()?.get_mut();
    let d = max_distance.max(0.0);
    let (p, _) = nav.sample_position(pos, [d; 3], false, false)?;
    let dist = ((p[0] - pos[0]).powi(2) + (p[1] - pos[1]).powi(2) + (p[2] - pos[2]).powi(2)).sqrt();
    (dist <= d).then_some(NavHit { position: p, normal: [0.0; 3], distance: dist, mask: 1 })
}

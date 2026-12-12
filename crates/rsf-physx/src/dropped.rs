//! What a server needs to simulate vanilla's dropped bodies: the scene settings, Unity's layer
//! matrix, body shapes from a world model's library parts, and mesh-sharing static actors.
//! research/physx-spike.md § Integration design.

use std::sync::Arc;

use rsf_physics::Geom;
use rsf_physics::library::PlacedPart;

use crate::local_pose;
use crate::replay::BASE_FLAGS;
use crate::statics::{StaticActor, actor};
use crate::{IGNORED_SUPPRESS, SceneCfg, Shape};

/// `DroppedItem`'s layer (generic_world.prefab, applied to its world model: `SetLayerRecursive`).
pub const DROPPED_LAYER: u32 = 31;

/// Vanilla's scene (§ Facts): PCM + CCD, MBP, wake reset 0.4, bounce 2, ccdThreshold ≤ 0.1,
/// ignored layer pairs suppressed. `collides`: Unity's layer matrix (rsf-server `truth::layers`).
pub fn scene_cfg(collides: [u32; 32]) -> SceneCfg {
    SceneCfg {
        bounce_threshold: 2.0,
        scene_flags: BASE_FLAGS,
        wake_counter_reset: 0.4,
        broadphase: 1,
        ccd_threshold: 0.01,
        collides,
        ignored: IGNORED_SUPPRESS,
        ..SceneCfg::default()
    }
}

/// `pp`'s static actor; meshes share one cooked copy per library mesh (`Shape::mesh_key`).
pub fn static_actor(pp: &PlacedPart, what: String) -> StaticActor {
    let mut a = actor(pp, what);
    if let Geom::Mesh { mesh, .. } = &pp.geom {
        a.shape.mesh_key = (Arc::as_ptr(mesh) as u64) | u64::from(a.shape.kind == Shape::CONVEX);
    }
    a
}

/// `pp` (a trigger collider) as a trigger static; `None` for a concave mesh, which Unity refuses as a trigger.
pub fn trigger_actor(pp: &PlacedPart) -> Option<StaticActor> {
    let mut a = static_actor(pp, String::new());
    a.shape.trigger = 1;
    (a.shape.kind != Shape::TRIMESH).then_some(a)
}

/// A body's shapes: the world model's parts placed at the origin, each shape's local position
/// rounded through the body's world pose `at`, `q` as Unity derives it (`local_pose::unity`). The
/// actors own the mesh buffers `Shape`s point into: keep them alive until the body is added.
pub fn body_parts(parts: &[PlacedPart], at: [f32; 3], q: [f32; 4], layer: u32) -> Vec<StaticActor> {
    parts
        .iter()
        .map(|pp| {
            let mut a = static_actor(pp, String::new());
            let c = local_pose::unity(at, q, [a.pose[0], a.pose[1], a.pose[2]]);
            a.pose[..3].copy_from_slice(&c);
            a.shape.layer = layer;
            a
        })
        .collect()
}

/// `body_parts` for parts of the body's own prefab, posed as Unity's native collider setter does it
/// (`rsf_physics::rigid::shape_pose`): each collider's chain from the body's root at `at`, `q` through world
/// space into the body frame, with lossyScale-scaled primitives. A part it can't take keeps `body_parts`'.
pub fn unity_body_parts(parts: &[PlacedPart], at: [f32; 3], q: [f32; 4], layer: u32) -> Vec<StaticActor> {
    use rsf_physics::library::{PartShape, Trs};
    use rsf_physics::rigid::attach::{Primitive, convex_shape_words, shape_words};
    let root = Trs { position: rsf_physics::v3(at[0], at[1], at[2]), rotation: rsf_physics::quat(q[0], q[1], q[2], q[3]), scale: rsf_physics::Vec3::ONE };
    let mut out = body_parts(parts, at, q, layer);
    for (a, pp) in out.iter_mut().zip(parts) {
        let chain: Vec<Trs> = std::iter::once(root).chain(pp.part.chain.iter().copied()).collect();
        let body = [root];
        let words = match pp.part.shape {
            PartShape::Box { center, size } => shape_words(Primitive::Box { size }, false, &chain, center, &body),
            PartShape::Sphere { center, radius } => shape_words(Primitive::Sphere { radius }, false, &chain, center, &body),
            PartShape::Capsule { center, radius, height, direction } => shape_words(Primitive::Capsule { radius, height, direction }, false, &chain, center, &body),
            PartShape::Mesh { .. } => convex_shape_words(false, &chain, &[], &body),
        };
        let Ok(w) = words else { continue };
        let f = |i: usize| f32::from_bits(w[i]);
        a.pose = [f(6), f(7), f(8), f(2), f(3), f(4), f(5)];
        match pp.part.shape {
            PartShape::Box { .. } => (a.shape.a, a.shape.b, a.shape.c) = (f(9), f(10), f(11)),
            PartShape::Sphere { .. } => a.shape.a = f(9),
            PartShape::Capsule { .. } => (a.shape.a, a.shape.b) = (f(9), f(10)),
            PartShape::Mesh { .. } => {}
        }
    }
    out
}

/// `body_parts`' shapes in the actor frame.
pub fn body_shapes(parts: &[StaticActor]) -> Vec<Shape<'_>> {
    parts
        .iter()
        .map(|a| {
            let mut s = a.shape();
            s.pose = a.pose;
            s
        })
        .collect()
}

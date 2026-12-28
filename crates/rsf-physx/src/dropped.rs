//! What a server needs to simulate vanilla's dropped bodies: the scene settings, Unity's layer
//! matrix, body shapes from a world model's library parts, and mesh-sharing static actors.
//! research/physx-spike.md § Integration design.

use std::sync::Arc;

use rsf_physics::library::{PartShape, PlacedPart, Trs};
use rsf_physics::rigid::attach::Primitive;
use rsf_physics::{Geom, Vec3};

use crate::local_pose;
use crate::replay::BASE_FLAGS;
use crate::statics::{StaticActor, actor};
use crate::{IGNORED_SUPPRESS, SceneCfg, Shape};

/// `DroppedItem`'s layer (generic_world.prefab, applied to its world model: `SetLayerRecursive`).
pub const DROPPED_LAYER: u32 = 31;

/// Vanilla's scene (§ Facts): PCM + CCD, MBP, wake reset 0.4, bounce 2, no `ccdThreshold` cap
/// (PhysicsManager's `m_FastMotionThreshold` is FLT_MAX), ignored layer pairs suppressed. `collides`: Unity's layer matrix (rsf-server `truth::layers`).
pub fn scene_cfg(collides: [u32; 32]) -> SceneCfg {
    SceneCfg {
        bounce_threshold: 2.0,
        scene_flags: BASE_FLAGS,
        wake_counter_reset: 0.4,
        broadphase: 1,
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

/// A library shape's primitive and centre; `None` for a mesh, centred at zero.
fn primitive(shape: PartShape) -> (Option<Primitive>, Vec3) {
    match shape {
        PartShape::Box { center, size } => (Some(Primitive::Box { size }), center),
        PartShape::Sphere { center, radius } => (Some(Primitive::Sphere { radius }), center),
        PartShape::Capsule { center, radius, height, direction } => (Some(Primitive::Capsule { radius, height, direction }), center),
        PartShape::Mesh { .. } => (None, Vec3::ZERO),
    }
}

/// `shape`'s pose (p, q) on the body whose transform chain is `body`, its collider's chain `chain` (root first), as
/// Unity hands it to setLocalPose (`rsf_physics::rigid::attach::local_pose`).
pub fn unity_shape_pose(shape: PartShape, chain: &[Trs], body: &[Trs]) -> [f32; 7] {
    let (prim, center) = primitive(shape);
    let (p, q) = rsf_physics::rigid::attach::local_pose(prim, chain, center, body);
    [p.x, p.y, p.z, q.x, q.y, q.z, q.w]
}

/// `body_parts` for parts of the body's own prefab, posed as Unity's native collider setter does it
/// (`rsf_physics::rigid::shape_pose`): each collider's chain from the body's root at `at`, `q` through world
/// space into the body frame, with lossyScale-scaled primitives and mesh scale; the pose un-normalized, as PhysX's
/// setLocalPose normalizes it. A part it can't take keeps `body_parts`'.
pub fn unity_body_parts(parts: &[PlacedPart], at: [f32; 3], q: [f32; 4], layer: u32) -> Vec<StaticActor> {
    use rsf_physics::rigid::attach::{convex_shape_words, shape_words};
    let root = Trs { position: rsf_physics::v3(at[0], at[1], at[2]), rotation: rsf_physics::quat(q[0], q[1], q[2], q[3]), scale: rsf_physics::Vec3::ONE };
    let mut out = body_parts(parts, at, q, layer);
    for (a, pp) in out.iter_mut().zip(parts) {
        let chain: Vec<Trs> = std::iter::once(root).chain(pp.part.chain.iter().copied()).collect();
        let body = [root];
        let words = match primitive(pp.part.shape) {
            (Some(prim), center) => shape_words(prim, false, &chain, center, &body),
            // TODO(exact): a scaled mesh of a boat or item keeps `body_parts`' pose and scale: Unity's words are only taped for a ram
            (None, _) if pp.part.chain.iter().any(|l| l.scale != Vec3::ONE) => continue,
            (None, _) => convex_shape_words(false, &chain, &[], &body),
        };
        let Ok(w) = words else { continue };
        let f = |i: usize| f32::from_bits(w[i]);
        a.pose = unity_shape_pose(pp.part.shape, &chain, &body);
        match pp.part.shape {
            PartShape::Box { .. } => (a.shape.a, a.shape.b, a.shape.c) = (f(9), f(10), f(11)),
            PartShape::Sphere { .. } => a.shape.a = f(9),
            PartShape::Capsule { .. } => (a.shape.a, a.shape.b) = (f(9), f(10)),
            PartShape::Mesh { .. } => a.shape.scale = [f(10), f(11), f(12)],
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

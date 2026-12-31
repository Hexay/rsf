//! A collider as Unity hands it to PhysX: one PxRigidStatic per collider. A mesh's actor sits at
//! its GameObject's transform, geometry scaled by `lossyScale` (PxMeshScale). A primitive's actor
//! sits at its world centre, `position + Matrix4x4.Rotate(rotation) · (center × lossyScale)`,
//! rotated `rotation × turn` (a capsule's axis turn, Y = −90° about z), its shape at identity:
//! the stone-collectable capsule cases are bit-exact only so (research/physx-spike.md § Stage 4).

use rsf_physics::Geom;
use rsf_physics::library::{PartShape, PlacedPart};

use crate::Shape;
use crate::statics::{StaticActor, baked, material};

/// Unity MeshColliderCookingOptions default (faster simulation, cleaning, welding, fast midphase).
pub const UNITY_COOK_DEFAULT: u32 = 30;

const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// A capsule's turn onto its axis `direction`.
fn capsule_turn(direction: u8) -> [f32; 4] {
    let h = std::f32::consts::FRAC_1_SQRT_2;
    match direction {
        0 => NO_TURN,
        1 => [0.0, 0.0, -h, h],
        _ => [0.0, h, 0.0, h],
    }
}

/// `pp`'s actor pose alone (no mesh copy): what a moved collider's actor is set to.
pub fn pose(pp: &PlacedPart) -> [f32; 7] {
    let (p, q, s) = (pp.position, pp.rotation, pp.lossy);
    let q4 = [q.x, q.y, q.z, q.w];
    let centred = |c: rsf_physics::Vec3, turn: [f32; 4]| {
        let c = c.mul_elem(s);
        let off = crate::replay::mat_rotate(q4, [c.x, c.y, c.z]);
        let r = crate::replay::qmul(q4, turn);
        [p.x + off[0], p.y + off[1], p.z + off[2], r[0], r[1], r[2], r[3]]
    };
    match pp.part.shape {
        PartShape::Box { center, .. } | PartShape::Sphere { center, .. } => centred(center, NO_TURN),
        PartShape::Capsule { center, direction, .. } => centred(center, capsule_turn(direction)),
        PartShape::Mesh { .. } => [p.x, p.y, p.z, q.x, q.y, q.z, q.w],
    }
}

pub fn actor(pp: &PlacedPart, what: String) -> StaticActor {
    let (s, a) = (pp.lossy, pp.lossy.abs());
    let shape = match (pp.part.shape, &pp.geom) {
        (PartShape::Box { size, .. }, _) => Shape::new(Shape::BOX, size.x * a.x * 0.5, size.y * a.y * 0.5, size.z * a.z * 0.5),
        (PartShape::Sphere { radius, .. }, _) => Shape::new(Shape::SPHERE, radius * a.max_element(), 0.0, 0.0),
        (PartShape::Capsule { radius, height, direction, .. }, _) => {
            let (along, across) = match direction {
                0 => (a.x, a.y.max(a.z)),
                1 => (a.y, a.x.max(a.z)),
                _ => (a.z, a.x.max(a.y)),
            };
            let r = radius * across;
            Shape::new(Shape::CAPSULE, r, (height * along * 0.5 - r).max(0.0), 0.0)
        }
        (PartShape::Mesh { convex, .. }, Geom::Mesh { mesh, .. }) => {
            let mut sh = Shape::new(if convex { Shape::CONVEX } else { Shape::TRIMESH }, 0.0, 0.0, 0.0);
            sh.scale = [s.x, s.y, s.z];
            sh.cook_flags = UNITY_COOK_DEFAULT;
            let verts: Vec<f32> = mesh.vertices().iter().flat_map(|v| [v.x, v.y, v.z]).collect();
            let tris: Vec<u32> = (0..mesh.triangle_count() as u32).flat_map(|t| mesh.triangle_indices(t)).collect();
            sh.nverts = (verts.len() / 3) as u32;
            sh.ntris = (tris.len() / 3) as u32;
            return finish(StaticActor::with_mesh(pose(pp), sh, what, verts, tris), pp);
        }
        (PartShape::Mesh { .. }, _) => unreachable!("a mesh part places as Geom::Mesh"),
    };
    finish(StaticActor::new(pose(pp), shape, what), pp)
}

fn finish(mut actor: StaticActor, pp: &PlacedPart) -> StaticActor {
    material(&mut actor.shape, pp.material.map(baked));
    actor.shape.layer = u32::from(pp.part.layer);
    actor.shape.excludes = pp.part.exclude_layers.cast_unsigned();
    actor
}

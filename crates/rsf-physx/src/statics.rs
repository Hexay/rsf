//! Static PhysX actors for a replay: DropOracle's ground box, or the real world around a
//! `world@x,z` drop built the way the server would: terrain from the `.map` "terrain" layer,
//! placements and world-generation meshes from colliders.bin (rsf-map, rsf-physics), and the
//! entities vanilla had there (autospawns differ per boot) from colliders.bin's entity prefabs.

use std::collections::HashMap;

use rsf_physics::library::{ColliderLibrary, PartShape, PhysMaterial, PlacedPart};
use rsf_physics::math::unity::euler;
use rsf_physics::{Geom, PhysicsWorld, quat, v3};

use crate::Shape;
use crate::oracle::Case;

/// One static actor. Owns the buffers its shape points into.
pub struct StaticActor {
    pub pose: [f32; 7],
    pub shape: Shape,
    pub what: String,
    /// A kinematic PxRigidDynamic instead of a PxRigidStatic (a collider under an isKinematic
    /// Rigidbody).
    pub kinematic: bool,
    verts: Vec<f32>,
    tris: Vec<u32>,
}

impl StaticActor {
    fn new(pose: [f32; 7], shape: Shape, what: String) -> StaticActor {
        StaticActor::with_mesh(pose, shape, what, Vec::new(), Vec::new())
    }

    fn with_mesh(pose: [f32; 7], shape: Shape, what: String, verts: Vec<f32>, tris: Vec<u32>) -> StaticActor {
        StaticActor { pose, shape, what, kinematic: false, verts, tris }
    }

    /// The shape with its pointers into this actor's buffers.
    pub fn shape(&self) -> Shape {
        let mut s = self.shape;
        if !self.verts.is_empty() {
            s.verts = self.verts.as_ptr();
        }
        if !self.tris.is_empty() {
            s.tris = self.tris.as_ptr();
        }
        s
    }
}

/// `[static friction, dynamic friction, bounciness, friction combine, bounce combine]`; `None` =
/// the project default "Generic" (0.6 / 0.6 / 0, Average).
pub fn material(s: &mut Shape, m: Option<[f32; 5]>) {
    let [sf, df, rest, fc, rc] = m.unwrap_or([0.6, 0.6, 0.0, 0.0, 0.0]);
    (s.static_friction, s.dynamic_friction, s.restitution) = (sf, df, rest);
    (s.friction_combine, s.restitution_combine) = (fc as u32, rc as u32);
}

pub fn baked(m: PhysMaterial) -> [f32; 5] {
    [m.static_friction, m.dynamic_friction, m.bounciness, f32::from(m.friction_combine), f32::from(m.bounce_combine)]
}

/// DropOracle's 40×1×40 box; `q` overrides its rotation.
pub fn ground_box(case: &Case, q: Option<[f32; 4]>) -> StaticActor {
    let g = &case.ground;
    let mut s = Shape::new(Shape::BOX, g.half[0], g.half[1], g.half[2]);
    s.contact_offset = g.contact_offset;
    material(&mut s, g.material);
    let q = q.unwrap_or(g.q);
    StaticActor::new([g.p[0], g.p[1], g.p[2], q[0], q[1], q[2], q[3]], s, "ground box".into())
}

/// How the terrain's cells are split (PxHeightFieldSample tess bit) and its height scale.
#[derive(Clone, Copy, Debug)]
pub struct TerrainOpts {
    pub tess: bool,
    pub height_scale_div: f32,
}

impl Default for TerrainOpts {
    fn default() -> Self {
        TerrainOpts { tess: true, height_scale_div: 32766.0 }
    }
}

/// The TerrainCollider as a PxHeightField over the whole map: rows run along x, columns along z.
/// Its material is an asset with the default's values.
pub fn terrain(map: &rsf_map::Map, opts: TerrainOpts) -> Result<StaticActor, String> {
    let raw = map.layer("terrain").ok_or("map has no terrain layer")?;
    let shorts: Vec<i16> = raw.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let res = (shorts.len() as f64).sqrt() as usize;
    if res * res != shorts.len() {
        return Err("terrain layer is not square".into());
    }
    let size = map.world.size as f32;
    let tess = if opts.tess { 0x80u32 } else { 0 };
    let mut tris = vec![0u32; res * res];
    for z in 0..res {
        for x in 0..res {
            tris[x * res + z] = u32::from(shorts[z * res + x] as u16) | (tess << 16);
        }
    }
    let cell = size / (res - 1) as f32;
    let mut s = Shape::new(Shape::HEIGHTFIELD, rsf_physics::terrain::SIZE_Y / opts.height_scale_div, cell, cell);
    s.nverts = res as u32;
    s.ntris = res as u32;
    s.layer = 23;
    let half = -size * 0.5;
    let pose = [half, rsf_physics::terrain::POSITION_Y, half, 0.0, 0.0, 0.0, 1.0];
    Ok(StaticActor::with_mesh(pose, s, format!("terrain {res}x{res}"), Vec::new(), tris))
}

/// Unity MeshColliderCookingOptions default (faster simulation, cleaning, welding, fast midphase).
pub const UNITY_COOK_DEFAULT: u32 = 30;

/// A collider as Unity hands it to PhysX: one PxRigidStatic per collider. A mesh's actor sits at
/// its GameObject's transform, geometry scaled by `lossyScale` (PxMeshScale). A primitive's actor
/// sits at its world centre, `position + Matrix4x4.Rotate(rotation) · (center × lossyScale)`,
/// rotated `rotation × turn` (a capsule's axis turn, Y = −90° about z), its shape at identity:
/// the stone-collectable capsule cases are bit-exact only so (research/physx-spike.md § Stage 4).
pub fn actor(pp: &PlacedPart, what: String) -> StaticActor {
    let (p, q, s) = (pp.position, pp.rotation, pp.lossy);
    let a = s.abs();
    let q4 = [q.x, q.y, q.z, q.w];
    let centred = |c: rsf_physics::Vec3, turn: [f32; 4], sh: Shape| {
        let c = c.mul_elem(s);
        let off = crate::replay::mat_rotate(q4, [c.x, c.y, c.z]);
        let r = crate::replay::qmul(q4, turn);
        StaticActor::new([p.x + off[0], p.y + off[1], p.z + off[2], r[0], r[1], r[2], r[3]], sh, what.clone())
    };
    const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    let actor = match (pp.part.shape, &pp.geom) {
        (PartShape::Box { center, size }, _) => {
            centred(center, NO_TURN, Shape::new(Shape::BOX, size.x * a.x * 0.5, size.y * a.y * 0.5, size.z * a.z * 0.5))
        }
        (PartShape::Sphere { center, radius }, _) => centred(center, NO_TURN, Shape::new(Shape::SPHERE, radius * a.max_element(), 0.0, 0.0)),
        (PartShape::Capsule { center, radius, height, direction }, _) => {
            let h = std::f32::consts::FRAC_1_SQRT_2;
            let (turn, along, across) = match direction {
                0 => (NO_TURN, a.x, a.y.max(a.z)),
                1 => ([0.0, 0.0, -h, h], a.y, a.x.max(a.z)),
                _ => ([0.0, h, 0.0, h], a.z, a.x.max(a.y)),
            };
            let r = radius * across;
            centred(center, turn, Shape::new(Shape::CAPSULE, r, (height * along * 0.5 - r).max(0.0), 0.0))
        }
        (PartShape::Mesh { convex, .. }, Geom::Mesh { mesh, .. }) => {
            let mut sh = Shape::new(if convex { Shape::CONVEX } else { Shape::TRIMESH }, 0.0, 0.0, 0.0);
            sh.scale = [s.x, s.y, s.z];
            sh.cook_flags = UNITY_COOK_DEFAULT;
            let verts: Vec<f32> = mesh.vertices().iter().flat_map(|v| [v.x, v.y, v.z]).collect();
            let tris: Vec<u32> = (0..mesh.triangle_count() as u32).flat_map(|t| mesh.triangle_indices(t)).collect();
            sh.nverts = (verts.len() / 3) as u32;
            sh.ntris = (tris.len() / 3) as u32;
            StaticActor::with_mesh([p.x, p.y, p.z, q.x, q.y, q.z, q.w], sh, what, verts, tris)
        }
        (PartShape::Mesh { .. }, _) => unreachable!("a mesh part places as Geom::Mesh"),
    };
    finish(actor, pp)
}

fn finish(mut actor: StaticActor, pp: &PlacedPart) -> StaticActor {
    material(&mut actor.shape, pp.material.map(baked));
    actor.shape.layer = u32::from(pp.part.layer);
    actor
}

/// Build 26139947's world inputs (`task physics:scene physics:bake`).
pub const MAP: &str = "out/m2-26139947/proceduralmap.1000.12345.289.map";
pub const LIBRARY: &str = "out/physics/26139947/colliders4.bin";
pub const STRINGPOOL: &str = "out/truth/26139947/stringpool.json";

/// The server-side world: the `.map`, colliders.bin, and prefab path → id.
pub struct WorldSrc {
    pub map: rsf_map::Map,
    pub physics: PhysicsWorld,
    pub lib: ColliderLibrary,
    pub ids: HashMap<String, u32>,
}

impl WorldSrc {
    pub fn load(map: &str, library: &str, stringpool: &str) -> Result<WorldSrc, String> {
        let bytes = std::fs::read(map).map_err(|e| format!("{map}: {e}"))?;
        let map = rsf_map::parse(&bytes).map_err(|e| format!("{e}"))?;
        let lib = ColliderLibrary::load(std::path::Path::new(library)).map_err(|e| format!("{library}: {e}"))?;
        let (physics, _) = PhysicsWorld::from_map(&map, &lib)?;
        let pool = std::fs::read_to_string(stringpool).map_err(|e| format!("{stringpool}: {e}"))?;
        let names = rsf_physics::library::read_stringpool(&pool).map_err(|e| e.to_string())?;
        let ids = names.into_iter().map(|(id, p)| (p.to_lowercase(), id)).collect();
        Ok(WorldSrc { map, physics, lib, ids })
    }

    /// This map's world-generation colliders, placed, with their library entries.
    pub fn world_parts(&self) -> Vec<(PlacedPart<'_>, &rsf_physics::library::WorldPart)> {
        let key = rsf_physics::library::map_key(&self.map);
        let parts = self.lib.world_parts().iter().filter(|w| w.map == key);
        self.lib.placed_world(key).into_iter().zip(parts).collect()
    }
}

/// Whether `g`'s bounds overlap `[lo, hi]`.
fn near(g: &Geom, lo: [f32; 3], hi: [f32; 3]) -> bool {
    let b = g.aabb();
    b.min.x <= hi[0] && b.max.x >= lo[0] && b.min.y <= hi[1] && b.max.y >= lo[1] && b.min.z <= hi[2] && b.max.z >= lo[2]
}

/// A `world@` case's statics: the terrain, then every map placement, world-generation mesh and
/// dumped entity collider within 2 m of vanilla's path of the body, on a layer in `mask` (`!0`:
/// every layer, for a scene whose filter keeps ignored-layer pairs: `Setup::collides`).
pub fn for_case(case: &Case, src: &WorldSrc, mask: u32, opts: TerrainOpts) -> Result<Vec<StaticActor>, String> {
    case.surface.as_ref().ok_or("not a world@ case")?;
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for s in &case.states {
        for a in 0..3 {
            (lo[a], hi[a]) = (lo[a].min(s[a] - 2.0), hi[a].max(s[a] + 2.0));
        }
    }
    let mut out = vec![terrain(&src.map, opts)?];
    let terrain_layer = 23;
    let same = |a: &StaticActor, b: &StaticActor| {
        a.pose == b.pose && a.shape.kind == b.shape.kind && a.shape.pose == b.shape.pose
    };
    let keep = |pp: &PlacedPart| {
        let layer = u32::from(pp.part.layer);
        layer != terrain_layer && mask & (1 << layer) != 0 && near(&pp.geom, lo, hi)
    };
    for (i, p) in src.map.world.prefabs.iter().enumerate() {
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        let parts = src.lib.placed_parts(p.id, v3(p.position.x, p.position.y, p.position.z), rot, v3(p.scale.x, p.scale.y, p.scale.z));
        out.extend(parts.iter().filter(|pp| keep(pp)).map(|pp| actor(pp, format!("placement {i} ({}) layer {}", p.id, pp.part.layer))));
    }
    for (pp, w) in src.world_parts() {
        if keep(&pp) {
            out.push(actor(&pp, format!("{} layer {}", w.name, pp.part.layer)));
        }
    }
    // Entities nested in monuments are map placement parts too (scene-diff): add those once.
    for a in entity_actors(case, src, &keep) {
        if !out.iter().any(|b| same(&a, b)) {
            out.push(a);
        }
    }
    Ok(out)
}

/// Every collider of ours (any layer) whose bounds overlap `[lo, hi]`: the broadphase pairs a
/// body resting there has (`--pairs`).
pub fn overlapping(case: &Case, src: &WorldSrc, lo: [f32; 3], hi: [f32; 3]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, p) in src.map.world.prefabs.iter().enumerate() {
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        for pp in src.lib.placed_parts(p.id, v3(p.position.x, p.position.y, p.position.z), rot, v3(p.scale.x, p.scale.y, p.scale.z)) {
            if near(&pp.geom, lo, hi) {
                out.push(format!("placement {i} ({}) layer {}", p.id, pp.part.layer));
            }
        }
    }
    for (pp, w) in src.world_parts() {
        if near(&pp.geom, lo, hi) {
            out.push(format!("{} layer {}", w.name, pp.part.layer));
        }
    }
    out.extend(entity_actors(case, src, &|pp| near(&pp.geom, lo, hi)).into_iter().map(|a| a.what));
    out
}

/// The dumped entities' colliders (`ncol` owners other than the body), from the library at the
/// dumped root pose; kinematic where vanilla's `nrb` lines say so.
pub fn entity_actors(case: &Case, src: &WorldSrc, keep: &dyn Fn(&PlacedPart) -> bool) -> Vec<StaticActor> {
    let (mut out, mut seen) = (Vec::new(), Vec::new());
    for (o, _) in &case.ncol {
        let Some(o) = o.as_ref().filter(|o| o.prefab.replace(' ', "_") != case.prefab && !seen.contains(*o)) else { continue };
        seen.push(o.clone());
        let Some(&id) = src.ids.get(&o.prefab.to_lowercase()) else {
            eprintln!("  entity {} not in the stringpool", o.prefab);
            continue;
        };
        let parts = src.lib.placed_parts(id, v3(o.p[0], o.p[1], o.p[2]), quat(o.q[0], o.q[1], o.q[2], o.q[3]), v3(o.scale[0], o.scale[1], o.scale[2]));
        if parts.is_empty() {
            eprintln!("  entity {} has no colliders in the library", o.prefab);
        }
        let name = o.prefab.rsplit('/').next().unwrap_or_default();
        for pp in parts.iter().filter(|pp| keep(pp)) {
            let mut a = actor(pp, format!("entity {name} layer {}", pp.part.layer));
            a.kinematic = case.owner_kinematic(o);
            out.push(a);
        }
    }
    out
}

/// Unity's whole layer collision matrix, for `Setup::collides`.
pub fn matrix(settings: &std::collections::BTreeMap<String, String>) -> [u32; 32] {
    std::array::from_fn(|l| collides(settings, l as u32))
}

/// Unity's collision-matrix mask for `layer` (DropOracle's `setting collides` lines).
pub fn collides(settings: &std::collections::BTreeMap<String, String>, layer: u32) -> u32 {
    settings.get(&format!("collides {layer}")).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(u32::MAX)
}

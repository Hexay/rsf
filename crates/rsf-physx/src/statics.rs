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
    verts: Vec<f32>,
    tris: Vec<u32>,
}

impl StaticActor {
    fn new(pose: [f32; 7], shape: Shape, what: String) -> StaticActor {
        StaticActor { pose, shape, what, verts: Vec::new(), tris: Vec::new() }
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
    let half = -size * 0.5;
    let pose = [half, rsf_physics::terrain::POSITION_Y, half, 0.0, 0.0, 0.0, 1.0];
    Ok(StaticActor { pose, shape: s, what: format!("terrain {res}x{res}"), verts: Vec::new(), tris })
}

/// Unity MeshColliderCookingOptions default (faster simulation, cleaning, welding, fast midphase).
pub const UNITY_COOK_DEFAULT: u32 = 30;

/// A collider as Unity hands it to PhysX: one PxRigidStatic at the collider GameObject's
/// transform; the shape's local pose is the scaled centre (and a capsule's axis turn), its
/// geometry scaled by `lossyScale`.
pub fn actor(pp: &PlacedPart, what: String) -> StaticActor {
    let (p, q, s) = (pp.position, pp.rotation, pp.lossy);
    let a = s.abs();
    let pose = [p.x, p.y, p.z, q.x, q.y, q.z, q.w];
    let local = |c: rsf_physics::Vec3, r: [f32; 4]| {
        let c = c.mul_elem(s);
        [c.x, c.y, c.z, r[0], r[1], r[2], r[3]]
    };
    let mut actor = match (pp.part.shape, &pp.geom) {
        (PartShape::Box { center, size }, _) => {
            let mut sh = Shape::new(Shape::BOX, size.x * a.x * 0.5, size.y * a.y * 0.5, size.z * a.z * 0.5);
            sh.pose = local(center, [0.0, 0.0, 0.0, 1.0]);
            StaticActor::new(pose, sh, what)
        }
        (PartShape::Sphere { center, radius }, _) => {
            let mut sh = Shape::new(Shape::SPHERE, radius * a.max_element(), 0.0, 0.0);
            sh.pose = local(center, [0.0, 0.0, 0.0, 1.0]);
            StaticActor::new(pose, sh, what)
        }
        (PartShape::Capsule { center, radius, height, direction }, _) => {
            let h = std::f32::consts::FRAC_1_SQRT_2;
            let (turn, along, across) = match direction {
                0 => ([0.0, 0.0, 0.0, 1.0], a.x, a.y.max(a.z)),
                1 => ([0.0, 0.0, h, h], a.y, a.x.max(a.z)),
                _ => ([0.0, -h, 0.0, h], a.z, a.x.max(a.y)),
            };
            let r = radius * across;
            let mut sh = Shape::new(Shape::CAPSULE, r, (height * along * 0.5 - r).max(0.0), 0.0);
            sh.pose = local(center, turn);
            StaticActor::new(pose, sh, what)
        }
        (PartShape::Mesh { convex, .. }, Geom::Mesh { mesh, .. }) => {
            let mut sh = Shape::new(if convex { Shape::CONVEX } else { Shape::TRIMESH }, 0.0, 0.0, 0.0);
            sh.scale = [s.x, s.y, s.z];
            sh.cook_flags = UNITY_COOK_DEFAULT;
            let verts: Vec<f32> = mesh.vertices().iter().flat_map(|v| [v.x, v.y, v.z]).collect();
            let tris: Vec<u32> = (0..mesh.triangle_count() as u32).flat_map(|t| mesh.triangle_indices(t)).collect();
            sh.nverts = (verts.len() / 3) as u32;
            sh.ntris = (tris.len() / 3) as u32;
            StaticActor { pose, shape: sh, what, verts, tris }
        }
        (PartShape::Mesh { .. }, _) => unreachable!("a mesh part places as Geom::Mesh"),
    };
    material(&mut actor.shape, pp.material.map(baked));
    actor
}

/// Build 26139947's world inputs. The library is this spike's bake (`--scene`: road meshes and
/// materials), kept apart from the server's `out/physics/26139947/colliders.bin`, whose readers
/// on other branches reject the new sections.
pub const MAP: &str = "out/m2-26139947/proceduralmap.1000.12345.289.map";
pub const LIBRARY: &str = "out/physx/colliders-26139947.bin";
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
}

/// Whether `g`'s bounds overlap `[lo, hi]`.
fn near(g: &Geom, lo: [f32; 3], hi: [f32; 3]) -> bool {
    let b = g.aabb();
    b.min.x <= hi[0] && b.max.x >= lo[0] && b.min.y <= hi[1] && b.max.y >= lo[1] && b.min.z <= hi[2] && b.max.z >= lo[2]
}

/// A `world@` case's statics: the terrain, then every map placement, world-generation mesh and
/// dumped entity collider within 2 m of vanilla's path of the body, on a layer it collides with.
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
    // Entities nested in monuments are map placement parts too (scene-diff): add those once.
    let mut push = |pp: PlacedPart, what: &dyn Fn() -> String, entity: bool| {
        let layer = u32::from(pp.part.layer);
        if layer != terrain_layer && mask & (1 << layer) != 0 && near(&pp.geom, lo, hi) {
            let a = actor(&pp, format!("{} layer {layer}", what()));
            if !(entity && out.iter().any(|b| same(&a, b))) {
                out.push(a);
            }
        }
    };
    for (i, p) in src.map.world.prefabs.iter().enumerate() {
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        let parts = src.lib.placed_parts(p.id, v3(p.position.x, p.position.y, p.position.z), rot, v3(p.scale.x, p.scale.y, p.scale.z));
        for pp in parts {
            push(pp, &|| format!("placement {i} ({})", p.id), false);
        }
    }
    for (pp, w) in src.lib.placed_world().into_iter().zip(src.lib.world_parts()) {
        push(pp, &|| w.name.clone(), false);
    }
    let mut seen = Vec::new();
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
        for pp in parts {
            push(pp, &|| format!("entity {}", o.prefab.rsplit('/').next().unwrap_or_default()), true);
        }
    }
    Ok(out)
}

/// Unity's collision-matrix mask for `layer` (DropOracle's `setting collides` lines).
pub fn collides(settings: &std::collections::BTreeMap<String, String>, layer: u32) -> u32 {
    settings.get(&format!("collides {layer}")).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(u32::MAX)
}

//! Static PhysX actors for a replay: DropOracle's ground box, or the real world around a
//! `world@x,z` drop built the way the server would: terrain from the `.map` "terrain" layer and
//! placements from colliders.bin (rsf-map, rsf-physics).

use rsf_physics::{ColliderRef, Geom, PhysicsWorld, QueryFilter, Volume, v3};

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

pub fn material(s: &mut Shape, m: Option<[f32; 5]>) {
    let [sf, df, rest, fc, rc] = m.unwrap_or([0.6, 0.6, 0.0, 0.0, 0.0]);
    (s.static_friction, s.dynamic_friction, s.restitution) = (sf, df, rest);
    (s.friction_combine, s.restitution_combine) = (fc as u32, rc as u32);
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
pub fn terrain(map: &rsf_map::Map, opts: TerrainOpts, contact_offset: f32, mat: Option<[f32; 5]>) -> Result<StaticActor, String> {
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
    s.contact_offset = contact_offset;
    material(&mut s, mat);
    let half = -size * 0.5;
    let pose = [half, rsf_physics::terrain::POSITION_Y, half, 0.0, 0.0, 0.0, 1.0];
    Ok(StaticActor { pose, shape: s, what: format!("terrain {res}x{res}"), verts: Vec::new(), tris })
}

/// The map's static colliders within `radius` of `centre` whose layer the body collides with.
pub fn placements(world: &PhysicsWorld, centre: [f32; 3], radius: f32, mask: u32, cook: u32, mat: Option<[f32; 5]>) -> Vec<StaticActor> {
    let mut refs = Vec::new();
    let volume = Volume::Sphere { center: v3(centre[0], centre[1], centre[2]), radius };
    world.overlap(&volume, &QueryFilter::mask(mask as i32), &mut refs);
    let mut out = Vec::new();
    for r in refs {
        let ColliderRef::Static(i) = r else { continue };
        let Some(c) = world.static_collider(i) else { continue };
        let what = format!("static {i} layer {:?}", c.layer);
        let mut a = match &c.geom {
            Geom::Box(b) => {
                let (p, q) = (b.center, b.rotation);
                StaticActor::new([p.x, p.y, p.z, q.x, q.y, q.z, q.w], Shape::new(Shape::BOX, b.half.x, b.half.y, b.half.z), what)
            }
            Geom::Sphere { center: p, radius } => StaticActor::new([p.x, p.y, p.z, 0.0, 0.0, 0.0, 1.0], Shape::new(Shape::SPHERE, *radius, 0.0, 0.0), what),
            Geom::Capsule { .. } => {
                eprintln!("  {what}: capsule statics not mapped yet, skipped");
                continue;
            }
            Geom::Mesh { mesh, position: p, rotation: q, scale, convex } => {
                let kind = if *convex { Shape::CONVEX } else { Shape::TRIMESH };
                let mut s = Shape::new(kind, 0.0, 0.0, 0.0);
                s.scale = [scale.x, scale.y, scale.z];
                s.cook_flags = cook;
                let verts: Vec<f32> = mesh.vertices().iter().flat_map(|v| [v.x, v.y, v.z]).collect();
                let tris: Vec<u32> = (0..mesh.triangle_count() as u32).flat_map(|t| mesh.triangle_indices(t)).collect();
                s.nverts = (verts.len() / 3) as u32;
                s.ntris = (tris.len() / 3) as u32;
                StaticActor { pose: [p.x, p.y, p.z, q.x, q.y, q.z, q.w], shape: s, what, verts, tris }
            }
        };
        material(&mut a.shape, mat);
        out.push(a);
    }
    out
}

/// The server-side world: the `.map` and every placement's colliders from colliders.bin.
pub struct WorldSrc {
    pub map: rsf_map::Map,
    pub physics: PhysicsWorld,
}

impl WorldSrc {
    pub fn load(map: &str, library: &str) -> Result<WorldSrc, String> {
        let bytes = std::fs::read(map).map_err(|e| format!("{map}: {e}"))?;
        let map = rsf_map::parse(&bytes).map_err(|e| format!("{e}"))?;
        let lib = rsf_physics::library::ColliderLibrary::load(std::path::Path::new(library)).map_err(|e| format!("{library}: {e}"))?;
        let (physics, _) = PhysicsWorld::from_map(&map, &lib)?;
        Ok(WorldSrc { map, physics })
    }
}

/// Unity MeshColliderCookingOptions default (faster simulation, cleaning, welding, fast midphase).
pub const UNITY_COOK_DEFAULT: u32 = 30;

/// A `world@` case's statics: the terrain plus the placements within 6 m of the surface point.
/// Materials and the terrain's contact offset come from vanilla's dump: colliders.bin has none.
pub fn for_case(case: &Case, src: &WorldSrc, mask: u32, opts: TerrainOpts) -> Result<Vec<StaticActor>, String> {
    let surface = case.surface.as_ref().ok_or("not a world@ case")?;
    let (co, tmat) = case.terrain.as_ref().map_or((0.01, None), |t| (t.contact_offset, t.material));
    let mut out = vec![terrain(&src.map, opts, co, tmat)?];
    let sc = case.surface_collider.as_ref();
    let cook = sc.filter(|c| c.kind == "MeshCollider").and_then(|c| c.params.get(1)?.parse().ok()).unwrap_or(UNITY_COOK_DEFAULT);
    let terrain_layer = 1 << 23;
    out.extend(placements(&src.physics, surface.point, 6.0, mask & !terrain_layer, cook, sc.and_then(|c| c.material)));
    Ok(out)
}

/// Unity's collision-matrix mask for `layer` (DropOracle's `setting collides` lines).
pub fn collides(settings: &std::collections::BTreeMap<String, String>, layer: u32) -> u32 {
    settings.get(&format!("collides {layer}")).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(u32::MAX)
}

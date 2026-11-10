//! Importing the world-generation colliders from vanilla's scene dump (`SceneDump.cs`, run by
//! `task physics:scene`): road, rail and river meshes are built by
//! `PathList.CreateMesh` at world generation, from the `.map` paths and the generated terrain, so
//! no bundle holds them. Regenerating them bit for bit would mean porting the spline and
//! terrain-snap code; the dump is per build and map like every other bake input.

use std::io;
use std::sync::Arc;

use super::actors::{NO_MATERIAL, PhysMaterial, WorldPart};
use super::{ColliderLibrary, Part, PartShape, Trs};
use crate::math::{quat, v3};
use crate::mesh::TriMesh;

#[derive(Default, Debug, Clone, Copy)]
pub struct SceneImport {
    pub lines: usize,
    pub world_meshes: usize,
    pub triangles: usize,
    pub broken: usize,
}

/// Identifies the world a scene dump belongs to: FNV-1a over the size, the paths (the meshes'
/// splines) and the terrain heights, so a re-saved `.map` (new timestamp) keeps its key.
pub fn map_key(map: &rsf_map::Map) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    eat(&map.world.size.to_le_bytes());
    for p in &map.world.paths {
        eat(p.name.as_bytes());
        p.nodes.iter().for_each(|n| [n.x, n.y, n.z].iter().for_each(|f| eat(&f.to_bits().to_le_bytes())));
    }
    eat(map.layer("terrain").unwrap_or_default());
    h
}

/// Adds every runtime mesh collider of the dump that no entity owns to `lib`'s world parts, for
/// the world whose `map_key` is `map`.
pub fn import_scene(lib: &mut ColliderLibrary, text: &str, map: u64) -> io::Result<SceneImport> {
    lib.world.retain(|w| w.map != map);
    let mut report = SceneImport::default();
    for (no, line) in text.lines().enumerate() {
        let Some(rest) = line.strip_prefix("scene ") else { continue };
        report.lines += 1;
        let mut w = rest.split_whitespace();
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("scene line {}: {m}", no + 1));
        let (Some(owner), Some(name), Some(kind)) = (w.next(), w.next(), w.next()) else {
            return Err(bad("short"));
        };
        let words: Vec<&str> = w.collect();
        if owner != "-" || kind != "MeshCollider" {
            continue;
        }
        let Some(parsed) = parse_mesh_line(&words) else {
            return Err(bad("unparsable MeshCollider fields"));
        };
        let Some(m) = parsed else { continue };
        let Some(mesh) = TriMesh::new(m.vertices, &m.indices) else {
            report.broken += 1;
            continue;
        };
        report.world_meshes += 1;
        report.triangles += mesh.triangle_count();
        lib.meshes.push(Arc::new(mesh));
        let material = m.material.map_or(NO_MATERIAL, |mat| intern(&mut lib.materials, mat));
        lib.world.push(WorldPart {
            map,
            name: name.to_string(),
            root: m.root,
            part: Part {
                layer: m.layer,
                exclude_layers: 0,
                chain: Vec::new(),
                shape: PartShape::Mesh { mesh: (lib.meshes.len() - 1) as u32, convex: m.convex },
            },
            material,
        });
    }
    Ok(report)
}

/// The index of `mat` in `table`, appended when new.
pub(super) fn intern(table: &mut Vec<PhysMaterial>, mat: PhysMaterial) -> u16 {
    let at = table.iter().position(|m| m.key() == mat.key()).unwrap_or_else(|| {
        table.push(mat);
        table.len() - 1
    });
    at as u16
}

struct Cursor<'a, I: Iterator<Item = &'a str>>(I);

impl<'a, I: Iterator<Item = &'a str>> Cursor<'a, I> {
    fn word(&mut self) -> Option<&'a str> {
        self.0.next()
    }

    /// `k` hex-encoded f32 words.
    fn n(&mut self, k: usize) -> Option<Vec<f32>> {
        (0..k).map(|_| u32::from_str_radix(self.word()?, 16).ok().map(f32::from_bits)).collect()
    }
}

struct MeshLine {
    layer: u8,
    root: Trs,
    material: Option<PhysMaterial>,
    convex: bool,
    vertices: Vec<crate::math::Vec3>,
    indices: Vec<u32>,
}

/// DropOracle.Col's fields after the kind: `None` when malformed, `Some(None)` for a solid
/// mesh without vertices (a prefab mesh) or a trigger / disabled collider.
fn parse_mesh_line(w: &[&str]) -> Option<Option<MeshLine>> {
    let mut c = Cursor(w.iter().copied());
    let (trigger, enabled, layer) = (c.word()?, c.word()?, c.word()?.parse::<u8>().ok()?);
    let (p, q, s) = (c.n(3)?, c.n(4)?, c.n(3)?);
    let _contact_offset = c.n(1)?;
    let material = match c.word()? {
        "def" => None,
        _ => {
            let v = c.n(3)?;
            let (fc, bc) = (c.word()?.parse().ok()?, c.word()?.parse().ok()?);
            Some(PhysMaterial { static_friction: v[0], dynamic_friction: v[1], bounciness: v[2], friction_combine: fc, bounce_combine: bc })
        }
    };
    let _bounds = c.n(6)?;
    let convex = c.word()? == "1";
    let _cook = c.word()?;
    let rest: Vec<&str> = c.0.by_ref().collect();
    // Dumps before the "-" placeholder left an unnamed mesh's name out entirely.
    let unnamed = rest.first().and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| {
        rest.get(1 + 3 * n).and_then(|t| t.parse::<usize>().ok()).is_some_and(|t| rest.len() == 2 + 3 * n + 3 * t)
    });
    let mut c = Cursor(rest.into_iter().skip(usize::from(!unnamed)));
    let count = c.word()?;
    if trigger != "0" || enabled != "1" || matches!(count, "skipped" | "unreadable") {
        return Some(None);
    }
    let vertices = (0..count.parse::<usize>().ok()?)
        .map(|_| c.n(3).map(|v| v3(v[0], v[1], v[2])))
        .collect::<Option<Vec<_>>>()?;
    let indices = (0..c.word()?.parse::<usize>().ok()? * 3).map(|_| c.word()?.parse().ok()).collect::<Option<Vec<u32>>>()?;
    let root = Trs { position: v3(p[0], p[1], p[2]), rotation: quat(q[0], q[1], q[2], q[3]), scale: v3(s[0], s[1], s[2]) };
    Some(Some(MeshLine { layer, root, material, convex, vertices, indices }))
}

//! `fidelity drawmatch <export>/<scene> <ours-dump>`: pairs every vanilla draw of a RenderDoc
//! capture with rsf-game's equivalent and reports the divergences, biggest first — missing
//! objects, extra objects, wrong LOD, and mis-shaded (wrong shader / constants / textures).
//!
//! Two modes, chosen from the data. With an `allconsts` export (`fidelity rdc export --draws
//! allconsts`) runtime.json carries one entry per draw with its `unity_ObjectToWorld`, so draws
//! pair **by world position** (true per-object). With the default deduped export (one entry per
//! program) it falls back to a **per-shader-family** reconciliation using `consts/index.json`'s
//! per-program use counts. docs/client/FIDELITY.md § Draw matching.

use crate::drawlist::DrawList;
use crate::oursinfo::{OursDraw, OursInfo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

mod report;
pub use report::write;

/// Position tolerance (m) for object-mode pairing.
const POS_TOL: f32 = 0.6;

#[derive(Deserialize)]
struct Action {
    eid: u64,
    #[serde(default)]
    draw: bool,
    #[serde(default)]
    indices: u32,
}

#[derive(Deserialize)]
struct Prog {
    eid: u64,
    uses: u32,
}

/// A runtime.json entry (shader-oracle `runtime --json`).
#[derive(Deserialize)]
struct VanNamed {
    scene: String,
    eid: u64,
    shader: String,
    #[serde(default)]
    instances: u32,
    #[serde(default)]
    path: String,
    /// Components past the field's width are `null` (NaN) in runtime.json.
    #[serde(default)]
    fields: Vec<(String, [Option<f32>; 4])>,
    /// Matrices/arrays register by register; stray NaN bit patterns serialize as `null`.
    #[serde(default)]
    registers: Vec<(String, Vec<[Option<f32>; 4]>)>,
}

/// One identified vanilla draw (or program representative) with what pairs it.
pub struct VanDraw {
    pub eid: u64,
    pub shader: String,
    pub path: String,
    pub instances: u32,
    pub num_indices: u32,
    /// Draws sharing this program (1 in object mode; `index.json` uses in family mode).
    pub uses: u32,
    pub world: Option<[f32; 3]>,
    pub consts: Vec<(String, [f32; 4])>,
}

impl VanDraw {
    /// Geometry footprint = index count over every draw of the program.
    pub fn weight(&self) -> u64 {
        self.num_indices as u64 * self.uses.max(1) as u64
    }
    fn surface(&self) -> bool {
        is_surface(&self.shader)
    }
}

/// A shader that draws a world-space surface into the G-buffer (not a pipeline/post/effect pass
/// that ours renders through its own pipeline or does not render at all).
pub fn is_surface(shader: &str) -> bool {
    const NON: &[&str] = &[
        "Post", "Scattering", "Time of Day", "Cloud", "Refraction", "Subsurface", "Decal",
        "Flare", "Fog", "Particles", "TextMeshPro", "Simple Water", "deprecated", "Display",
        "Displace", "SpatialEnvironment", "Coverage", "MultiCopy", "CopyCameraDepth", "Bloom",
        "CombineInteractions", "Downsample", "Deferred Decal", "Biome",
    ];
    !shader.starts_with("Hidden/") && !NON.iter().any(|p| shader.contains(p))
}

fn material_const(name: &str) -> bool {
    const GLOBAL: &[&str] = &[
        "Time", "Camera", "Projection", "Screen", "ZBuffer", "unity_", "Fog", "Ambient",
        "Scattering", "TOD_", "Terrain_", "Splat", "_Water", "Sky", "Shadow", "Exposure",
        "_Light", "World",
    ];
    name.starts_with('_') && !name.ends_with("[0]") && !GLOBAL.iter().any(|g| name.contains(g))
}

fn world_of(regs: &[(String, Vec<[Option<f32>; 4]>)]) -> Option<[f32; 3]> {
    // Row-major unity_ObjectToWorld: translation is column 3 of rows 0, 1, 2.
    let (_, rows) = regs.iter().find(|(n, _)| n == "unity_ObjectToWorld")?;
    Some([rows.first()?[3]?, rows.get(1)?[3]?, rows.get(2)?[3]?])
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let t = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", path.display()))
}

/// Loads the vanilla draws of one scene from an export directory and its run's runtime.json.
fn load_vanilla(export_scene: &Path, runtime: &Path) -> Result<Vec<VanDraw>, String> {
    let scene = export_scene
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("export scene path has no name")?;
    let actions: Vec<Action> = read_json(&export_scene.join("actions.json"))?;
    let idx: BTreeMap<u64, u32> = read_json::<Vec<Prog>>(&export_scene.join("consts/index.json"))
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.eid, p.uses))
        .collect();
    let named: Vec<VanNamed> = read_json(runtime)?;
    let indices: BTreeMap<u64, u32> = actions
        .iter()
        .filter(|a| a.draw)
        .map(|a| (a.eid, a.indices))
        .collect();
    Ok(named
        .into_iter()
        .filter(|n| n.scene == scene)
        .map(|n| VanDraw {
            num_indices: indices.get(&n.eid).copied().unwrap_or(0),
            uses: idx.get(&n.eid).copied().unwrap_or(1),
            world: world_of(&n.registers),
            consts: n
                .fields
                .into_iter()
                .filter(|(f, _)| material_const(f))
                .map(|(f, v)| (f, v.map(|x| x.unwrap_or(f32::NAN))))
                .collect(),
            eid: n.eid,
            shader: n.shader,
            path: n.path,
            instances: n.instances.max(1),
        })
        .collect())
}

/// Loads rsf-game's draws for the scene: `ours-info.json` (resolved shaders) if present, else
/// `drawlist.json` (positions, kinds and material ids only; shaders blank).
fn load_ours(dump: &Path) -> Result<OursInfo, String> {
    let info = dump.join(crate::oursinfo::FILE);
    if info.is_file() {
        return OursInfo::read(&info);
    }
    let list = DrawList::read(dump)?;
    let draws = list
        .draws
        .iter()
        .map(|d| {
            let m = &list.materials[d.material as usize];
            let mesh = &list.meshes[d.mesh as usize];
            OursDraw {
                world: d.world,
                kind: d.kind.clone(),
                shader: String::new(),
                material: String::new(),
                mat_path_id: m.path_id,
                mesh_cab: mesh.mesh.cab.clone(),
                mesh_path_id: mesh.mesh.path_id,
                submesh: mesh.submesh,
                index_count: 0,
                colors: Vec::new(),
                textures: Vec::new(),
            }
        })
        .collect();
    Ok(OursInfo {
        terrain: list.terrain,
        ocean: list.ocean.is_some(),
        scene: String::new(),
        camera: list.camera,
        draws,
        skipped: list.skipped,
    })
}

/// A vanilla↔ours object pair, or an unmatched draw on one side.
pub struct Pair {
    pub van: Option<usize>,
    pub ours: Option<usize>,
    pub dist: f32,
}

/// Greedy nearest-position pairing of surface vanilla objects to our prefab draws.
fn pair_objects(van: &[VanDraw], ours: &[OursDraw]) -> Vec<Pair> {
    let oi: Vec<usize> = (0..ours.len()).filter(|&i| ours[i].kind == "prefab").collect();
    let mut used = vec![false; ours.len()];
    let mut pairs = Vec::new();
    // Largest vanilla objects claim their nearest first.
    let mut order: Vec<usize> = (0..van.len())
        .filter(|&i| van[i].world.is_some() && van[i].instances <= 1 && van[i].surface())
        .collect();
    order.sort_by_key(|&i| std::cmp::Reverse(van[i].num_indices));
    for &i in &order {
        let Some(w) = van[i].world else { continue };
        let best = oi
            .iter()
            .filter(|&&j| !used[j])
            .map(|&j| (j, dist2(w, ours[j].world_pos())))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((j, d2)) if d2 <= POS_TOL * POS_TOL => {
                used[j] = true;
                pairs.push(Pair { van: Some(i), ours: Some(j), dist: d2.sqrt() });
            }
            _ => pairs.push(Pair { van: Some(i), ours: None, dist: f32::INFINITY }),
        }
    }
    for &j in &oi {
        if !used[j] {
            pairs.push(Pair { van: None, ours: Some(j), dist: f32::INFINITY });
        }
    }
    pairs
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

pub struct Report {
    pub scene: String,
    pub mode: &'static str,
    pub van: Vec<VanDraw>,
    pub ours: Vec<OursDraw>,
    pub pairs: Vec<Pair>,
    /// rsf-game drew terrain / ocean through its own path (not `draws`): those vanilla families
    /// are not really missing.
    pub ours_terrain: bool,
    pub ours_ocean: bool,
}

pub fn run(export_scene: &Path, runtime: &Path, dump: &Path) -> Result<Report, String> {
    let mut van = load_vanilla(export_scene, runtime)?;
    let ours = load_ours(dump)?;
    let drawcalls: u64 = van.iter().map(|v| v.uses.max(1) as u64).sum();
    let per_draw = van.len() as u64;
    let object = per_draw * 2 >= drawcalls && van.iter().any(|v| v.world.is_some());
    // In object mode each runtime entry is one drawcall, so it stands for itself, not a program.
    if object {
        for v in &mut van {
            v.uses = 1;
        }
    }
    let scene = export_scene
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pairs = if object { pair_objects(&van, &ours.draws) } else { Vec::new() };
    Ok(Report {
        scene,
        mode: if object { "object" } else { "family" },
        van,
        ours: ours.draws,
        pairs,
        ours_terrain: ours.terrain,
        ours_ocean: ours.ocean,
    })
}

/// A cross-side family row.
#[derive(Serialize)]
pub struct Family {
    pub shader: String,
    pub van_draws: u32,
    pub van_index: u64,
    pub ours_draws: u32,
    pub ours_index: u64,
}

#[cfg(test)]
mod tests;

//! The G-buffer pass: every listed draw with its material's vanilla G-buffer variant, into
//! RT0..RT3 + depth. Draws whose material has no G-buffer pass (forward-only, transparent) or
//! fails to load are counted by reason.

use super::camera::M4;
use super::material::{self, Ctx, GMaterial};
use super::mesh::Meshes;
use crate::assets;
use crate::d3d::pipeline::Geometry;
use crate::d3d::scene::SceneTargets;
use fidelity::drawlist::{DrawList, world_matrix};
use rsf_assets::SectionId;
use rsf_assets::typed::TexEnv;
use std::collections::{BTreeMap, HashMap};

/// RT0..RT3; RT4 (rendering layers, uint) stays unbound.
pub const GBUFFER_TARGETS: usize = 4;

#[derive(Default, Debug)]
pub struct Stats {
    pub draws: usize,
    pub drawn: usize,
    /// Drawn with a closest (not keyword-exact) variant.
    pub inexact: usize,
    /// Draws not drawn, by reason.
    pub skipped: BTreeMap<String, usize>,
    /// Drawn draws per shader.
    pub shaders: BTreeMap<String, usize>,
    /// Drawn draws per "shader | material".
    pub materials: BTreeMap<String, usize>,
}

impl Stats {
    fn skip(&mut self, why: &str) {
        *self.skipped.entry(why.to_string()).or_default() += 1;
    }
}

/// Short reason for the stats table: the error up to the first detail.
fn reason(e: &str) -> String {
    match e.split_once(": ") {
        Some((shader, why)) if why.starts_with("transparent") => format!("transparent ({shader})"),
        Some((shader, why)) if why.starts_with("no G-buffer") => format!("forward only ({shader})"),
        Some((shader, why)) if why.starts_with("needs terrain") => {
            format!("terrain globals ({shader})")
        }
        _ => e.chars().take(80).collect(),
    }
}

/// Every listed material's textures, decoded in parallel up front (serial decoding was half of
/// the G-buffer pass).
fn prefetch_textures(c: &mut Ctx<'_, '_>, list: &DrawList) {
    let mut wanted: Vec<(SectionId, TexEnv)> = Vec::new();
    for key in &list.materials {
        let Some(id) = c.res.cab(&key.cab) else {
            continue;
        };
        if let Ok(m) = assets::material(c.res, id, key.path_id) {
            let envs = m.material.tex_envs.iter().map(|(_, e)| *e);
            wanted.extend(envs.filter(|e| !e.texture.is_null()).map(|e| (id, e)));
        }
    }
    c.textures.prefetch(c.dx, c.res, &wanted);
}

pub fn render(c: &mut Ctx<'_, '_>, t: &SceneTargets, list: &DrawList, only: Option<&str>) -> Stats {
    let mut stats = Stats {
        draws: list.draws.iter().filter(|d| d.kind != "shadow_only").count(),
        ..Default::default()
    };
    let mut materials: HashMap<u32, Result<GMaterial, String>> = HashMap::new();
    let mut meshes = Meshes::default();
    let mut geometry: HashMap<u32, Option<Geometry>> = HashMap::new();
    prefetch_textures(c, list);
    for d in list.draws.iter().filter(|d| d.kind != "shadow_only") {
        let mat = materials.entry(d.material).or_insert_with(|| {
            let key = &list.materials[d.material as usize];
            let id = c
                .res
                .cab(&key.cab)
                .ok_or_else(|| format!("section {} missing", key.cab))?;
            material::load(c, id, key.path_id, material::PassKind::GBuffer)
                .map_err(|e| e.to_string())
        });
        let m = match mat {
            Ok(m) => m,
            Err(e) => {
                stats.skip(&reason(e));
                continue;
            }
        };
        if only.is_some_and(|s| s != m.shader && s != m.name) {
            stats.skip("--only");
            continue;
        }
        let geo = geometry.entry(d.mesh).or_insert_with(|| {
            let r = &list.meshes[d.mesh as usize];
            let data = meshes.get(c.res, &r.mesh)?;
            let idx = data
                .submeshes
                .get(r.submesh as usize)
                .filter(|i| !i.is_empty())?;
            Geometry::new(c.dx, &data.vertices, idx).ok()
        });
        let Some(geo) = geo else {
            stats.skip("mesh unreadable");
            continue;
        };
        let o2w: M4 = world_matrix(&d.world);
        m.set_object(c.dx, &o2w);
        let outs = &m.pass.targets[..m.pass.targets.len().min(GBUFFER_TARGETS)];
        t.draw(c.dx, &m.pass.program, &m.bind, geo, m.cull, outs);
        stats.drawn += 1;
        if !(m.pass.vs.exact && m.pass.ps.exact) {
            stats.inexact += 1;
        }
        *stats.shaders.entry(m.shader.clone()).or_default() += 1;
        *stats.materials.entry(format!("{} | {}", m.shader, m.name)).or_default() += 1;
    }
    stats
}

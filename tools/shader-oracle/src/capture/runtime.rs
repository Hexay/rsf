//! `runtime --export <dir>[,<dir>...] [--out summary.md] [--json values.json]`: the values a
//! vanilla frame actually uploaded (camera planes, exposure, sun, ambient, foliage `_BaseColor`,
//! terrain splat colours, sky, clouds, ocean), from `fidelity rdc export`'s draws/ and consts/
//! dumps, named through each draw's identified variant layout. One identification pass over the
//! install serves every export. docs/client/FIDELITY.md § RenderDoc path.

use super::identify::{self, Identified};
use super::model::DrawDir;
use super::runtime_md;
use crate::assets::{self, Res};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Registers kept per matrix/array: matrices whole, long arrays (bone palettes, Poisson disks)
/// cut short.
const MAX_REGISTERS: usize = 16;

#[derive(Serialize)]
pub struct Tiny {
    pub stage: String,
    pub slot: u32,
    pub name: String,
    pub format: String,
    pub size: [u32; 2],
    pub texels: Vec<[f32; 4]>,
}

/// One identified draw with every named constant.
#[derive(Serialize)]
pub struct Named {
    pub scene: String,
    pub eid: u64,
    pub source: &'static str,
    pub path: String,
    pub instances: u32,
    pub shader: String,
    pub sub: usize,
    pub pass: usize,
    pub fields: Vec<(String, [f32; 4])>,
    /// Matrices and arrays register by register (`fields` has their first only).
    pub registers: Vec<(String, Vec<[f32; 4]>)>,
    pub tiny: Vec<Tiny>,
    #[serde(skip)]
    pub ps_cbuffers: Vec<(u32, Vec<u8>)>,
}

impl Named {
    /// PS `cb<slot>[register]` as four floats.
    pub fn raw_ps(&self, slot: u32, register: u32) -> Option<[f32; 4]> {
        let (_, b) = self.ps_cbuffers.iter().find(|(s, _)| *s == slot)?;
        let at = register as usize * 16;
        let b = b.get(at..at + 16)?;
        Some([0, 1, 2, 3].map(|i| f32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]])))
    }
}

pub struct Scan {
    pub named: Vec<Named>,
    /// Per scene: (dumped draws, identified).
    pub counts: Vec<(String, usize, usize)>,
}

fn draw_dirs(export: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    for source in ["draws", "consts"] {
        let Ok(rd) = std::fs::read_dir(export.join(source)) else {
            continue;
        };
        let mut dirs: Vec<_> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("draw.json").is_file())
            .collect();
        dirs.sort();
        out.extend(dirs.into_iter().map(|d| (source, d)));
    }
    out
}

fn texel(v: &[serde_json::Value]) -> [f32; 4] {
    let mut out = [f32::NAN; 4];
    for (o, x) in out.iter_mut().zip(v) {
        *o = x.as_f64().map_or(f32::NAN, |f| f as f32);
    }
    out
}

fn tiny_textures(dd: &DrawDir, id: &Identified) -> Vec<Tiny> {
    let mut out = Vec::new();
    for (stage, layout) in [("ps", &id.ps), ("vs", &id.vs)] {
        let Some(st) = dd.draw.stages.get(stage) else {
            continue;
        };
        for t in st.textures.iter().filter(|t| !t.texels.is_empty()) {
            let name = layout
                .iter()
                .flat_map(|l| &l.textures)
                .find(|s| s.slot == t.slot as i32)
                .map_or(String::new(), |s| s.name.clone());
            out.push(Tiny {
                stage: stage.into(),
                slot: t.slot,
                name,
                format: t.view_format.clone(),
                size: [t.width >> t.first_mip, t.height >> t.first_mip].map(|v| v.max(1)),
                texels: t.texels.iter().map(|v| texel(v)).collect(),
            });
        }
    }
    out
}

fn code(dd: &DrawDir, stage: &str) -> Res<Vec<u8>> {
    Ok(dd
        .draw
        .stages
        .get(stage)
        .map(|s| dd.bytes(&s.code))
        .transpose()?
        .unwrap_or_default())
}

pub fn scan(exports: &[PathBuf]) -> Res<Scan> {
    let mut loaded = Vec::new();
    let mut codes: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut index: HashMap<(Vec<u8>, Vec<u8>), usize> = HashMap::new();
    for export in exports {
        let scene = export
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        for (source, dir) in draw_dirs(export) {
            let dd = DrawDir::load(&dir)?;
            let key = (code(&dd, "vs")?, code(&dd, "ps")?);
            let next = codes.len();
            let i = *index.entry(key.clone()).or_insert(next);
            if i == next {
                codes.push(key);
            }
            loaded.push((scene.clone(), source, dd, i));
        }
    }
    println!(
        "runtime: {} dumped draws, {} distinct programs; identifying",
        loaded.len(),
        codes.len()
    );
    let lib = assets::open()?;
    let res = rsf_assets::Resolver::new(&lib);
    let data = assets::resources_assets()?;
    let loose = assets::loose_all(&res, &data)?;
    let ids = identify::find_all(&res, &loose, &codes);
    let mut counts: Vec<(String, usize, usize)> = Vec::new();
    let mut named = Vec::new();
    for (scene, source, dd, i) in loaded {
        match counts.last_mut() {
            Some(c) if c.0 == scene => c.1 += 1,
            _ => counts.push((scene.clone(), 1, 0)),
        }
        let Some(id) = &ids[i] else { continue };
        if let Some(c) = counts.last_mut() {
            c.2 += 1;
        }
        let (mut fields, mut registers) = (Vec::new(), Vec::new());
        for (layout, stage) in [(&id.ps, "ps"), (&id.vs, "vs")] {
            if let Some(l) = layout {
                let cb = dd.cbuffers(stage)?;
                fields.extend(identify::named_values(l, &cb));
                registers.extend(identify::named_registers(l, &cb, MAX_REGISTERS));
            }
        }
        let d = &dd.draw;
        named.push(Named {
            scene: scene.clone(),
            eid: d.eid,
            source,
            path: d.path.join(" / "),
            instances: d.num_instances.max(1),
            shader: id.shader.clone(),
            sub: id.sub,
            pass: id.pass,
            tiny: tiny_textures(&dd, id),
            fields,
            registers,
            ps_cbuffers: dd.cbuffers("ps")?,
        });
    }
    Ok(Scan { named, counts })
}

pub fn cli(exports: &[PathBuf], out: Option<&Path>, json: Option<&Path>) -> Res<bool> {
    let s = scan(exports)?;
    if let Some(j) = json {
        std::fs::write(j, serde_json::to_string_pretty(&s.named)?)?;
        println!("runtime: every named value -> {}", j.display());
    }
    let md = runtime_md::markdown(&s);
    match out {
        Some(o) => {
            std::fs::write(o, &md)?;
            println!("runtime: summary -> {}", o.display());
        }
        None => print!("{md}"),
    }
    Ok(s.counts.iter().any(|c| c.2 > 0))
}

//! A draw exported by `fidelity rdc export --draws` (tools/fidelity/rdc/rdc_draw.py):
//! draws/<eid>/draw.json plus the raw files beside it.

use crate::assets::Res;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
pub struct Draw {
    pub eid: u64,
    pub api: String,
    pub name: String,
    #[serde(default)]
    pub path: Vec<String>,
    pub indexed: bool,
    pub num_indices: u32,
    pub num_instances: u32,
    pub index_offset: u32,
    pub base_vertex: i32,
    pub vertex_offset: u32,
    pub instance_offset: u32,
    pub stages: BTreeMap<String, Stage>,
    pub topology: String,
    #[serde(default)]
    pub index_buffer: Option<IndexBuffer>,
    pub vertex_buffers: Vec<VertexBuffer>,
    pub layout: Vec<Element>,
    pub viewport: [f32; 6],
    pub raster: Raster,
    pub depth: Depth,
    pub blend: Vec<serde_json::Value>,
    pub targets: Vec<TargetFile>,
}

#[derive(Debug, Deserialize)]
pub struct Stage {
    pub code: String,
    pub encoding: String,
    pub cbuffers: Vec<CBuffer>,
    pub textures: Vec<Texture>,
    pub samplers: Vec<Sampler>,
}

#[derive(Debug, Deserialize)]
pub struct CBuffer {
    pub slot: u32,
    pub file: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Texture {
    pub slot: u32,
    pub view_format: String,
    pub texture_type: String,
    pub width: u32,
    pub height: u32,
    pub first_mip: u32,
    pub num_mips: u32,
    pub first_slice: u32,
    pub num_slices: u32,
    pub files: Vec<SubFile>,
    /// Texel values of tiny textures (consts dumps); NaN/inf arrive as strings.
    #[serde(default)]
    pub texels: Vec<Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
pub struct SubFile {
    pub slice: u32,
    pub mip: u32,
    pub file: String,
}

#[derive(Debug, Deserialize)]
pub struct Sampler {
    pub slot: u32,
    pub state: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct IndexBuffer {
    pub file: String,
    pub stride: u32,
}

#[derive(Debug, Deserialize)]
pub struct VertexBuffer {
    pub slot: u32,
    pub file: String,
    pub stride: u32,
}

#[derive(Debug, Deserialize)]
pub struct Element {
    pub semantic: String,
    pub index: u32,
    pub slot: u32,
    pub offset: u32,
    pub format: String,
    pub per_instance: bool,
    pub step_rate: u32,
}

#[derive(Debug, Deserialize)]
pub struct Raster {
    pub fill: String,
    pub cull: String,
    pub front_ccw: bool,
}

#[derive(Debug, Deserialize)]
pub struct Depth {
    pub enable: bool,
    pub write: bool,
    pub func: String,
}

#[derive(Debug, Deserialize)]
pub struct TargetFile {
    pub slot: String,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub before: String,
    pub after: String,
}

/// A loaded draw directory.
pub struct DrawDir {
    pub dir: PathBuf,
    pub draw: Draw,
}

impl DrawDir {
    pub fn load(dir: &Path) -> Res<Self> {
        let path = dir.join("draw.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let draw = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            draw,
        })
    }

    pub fn bytes(&self, rel: &str) -> Res<Vec<u8>> {
        let p = self.dir.join(rel);
        Ok(std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?)
    }

    /// `(slot, bytes)` of a stage's constant buffers.
    pub fn cbuffers(&self, stage: &str) -> Res<Vec<(u32, Vec<u8>)>> {
        let Some(s) = self.draw.stages.get(stage) else {
            return Ok(Vec::new());
        };
        s.cbuffers
            .iter()
            .filter_map(|c| c.file.as_ref().map(|f| (c.slot, f)))
            .map(|(slot, f)| Ok((slot, self.bytes(f)?)))
            .collect()
    }
}

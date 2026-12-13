//! The client's compiled D3D11 shaders as modules a wgpu renderer can run: found in the install
//! ([`find`]), DXBC -> SPIR-V by vkd3d ([`vkd3d`]), patched ([`spirv`]), SPIR-V -> WGSL by naga
//! where it validates ([`wgsl`]), with the interface reflected ([`interface`]; names and offsets
//! from the Unity layouts, [`fill`]) and results cached per user ([`cache`]). README has the why.

pub mod cache;
pub mod fill;
pub mod find;
#[cfg(feature = "wgpu")]
pub mod gpu;
pub mod interface;
pub mod material;
pub mod mirror;
pub mod nan;
pub mod spirv;
pub mod vkd3d;
pub mod wgsl;

use cache::Cache;
use interface::{Io, Resource, Semantic, StageKind};
use rsf_assets::shader::params::Layout;
use std::sync::OnceLock;

/// The vertex inputs that hold object-space vectors (semantic index 0).
pub const OBJECT_VECTORS: [&str; 3] = ["POSITION", "NORMAL", "TANGENT"];

/// One shader stage, translated.
#[derive(Clone, Debug)]
pub struct Stage {
    pub kind: StageKind,
    /// Bind group (WGSL) / descriptor set (SPIR-V) of every resource.
    pub group: u32,
    /// Sorted by WGSL binding; the index is the SPIR-V binding.
    pub resources: Vec<Resource>,
    pub inputs: Vec<Io>,
    pub outputs: Vec<Io>,
    /// The DXBC input signature: the semantic each input location (= register) carries.
    pub semantics: Vec<Semantic>,
    /// Entry point `main`; Err = why naga could not produce WGSL (use [`Self::spirv`]).
    pub wgsl: Result<String, String>,
    /// vkd3d's module for SPIR-V passthrough on Vulkan, entry point `main`.
    pub spirv: Vec<u32>,
}

impl Stage {
    /// The SPIR-V binding of `r`: its rank, because wgpu-hal numbers Vulkan bindings by a
    /// running counter over the layout's entries.
    pub fn spirv_binding(&self, r: &Resource) -> u32 {
        self.resources.iter().position(|x| x == r).unwrap_or(0) as u32
    }
}

/// A pass variant: both stages (vertex resources in group 0, fragment in group 1) and the Unity
/// layouts that name their constant-buffer fields and texture slots.
#[derive(Clone, Debug)]
pub struct Pass {
    pub vs: Stage,
    pub ps: Stage,
    pub vs_layout: Layout,
    pub ps_layout: Layout,
}

/// Translates stages, with the user's disk cache in front of vkd3d and naga's WGSL writer.
pub struct Translator {
    cache: Option<Cache>,
    vkd3d: OnceLock<Result<vkd3d::Vkd3d, String>>,
}

impl Default for Translator {
    fn default() -> Self {
        Self::new(Cache::user())
    }
}

impl Translator {
    pub fn new(cache: Option<Cache>) -> Self {
        Self {
            cache,
            vkd3d: OnceLock::new(),
        }
    }

    fn raw_spirv(&self, key: &str, dxbc: &[u8]) -> Result<Vec<u32>, String> {
        if let Some(hit) = self.cache.as_ref().and_then(|c| c.get(key, "spv")) {
            return Ok(spirv::words(&hit));
        }
        let vkd3d = self.vkd3d.get_or_init(vkd3d::Vkd3d::load).as_ref().map_err(Clone::clone)?;
        let words = vkd3d.compile(dxbc)?;
        if let Some(c) = &self.cache {
            c.put(key, "spv", &spirv::bytes(&words));
        }
        Ok(words)
    }

    pub fn pass(&self, blobs: &find::PassBlobs) -> Result<Pass, String> {
        self.pass_with(blobs, false)
    }

    /// [`Self::pass`] for a mesh stored mirrored along z: the vertex stage reads
    /// [`OBJECT_VECTORS`] with z negated, so it computes on the mesh as Unity holds it.
    pub fn mesh_pass(&self, blobs: &find::PassBlobs) -> Result<Pass, String> {
        self.pass_with(blobs, true)
    }

    fn pass_with(&self, blobs: &find::PassBlobs, mirrored: bool) -> Result<Pass, String> {
        Ok(Pass {
            vs: self.stage_with(&blobs.vs.dxbc, 0, mirrored)?,
            ps: self.stage(&blobs.ps.dxbc, 1)?,
            vs_layout: blobs.vs.layout.clone(),
            ps_layout: blobs.ps.layout.clone(),
        })
    }

    /// One DXBC container as a stage whose resources sit in bind group `group`.
    pub fn stage(&self, dxbc: &[u8], group: u32) -> Result<Stage, String> {
        self.stage_with(dxbc, group, false)
    }

    fn stage_with(&self, dxbc: &[u8], group: u32, mirrored: bool) -> Result<Stage, String> {
        let key = cache::key(dxbc);
        let semantics = interface::input_semantics(dxbc);
        let mut passthrough = spirv::legalize(&self.raw_spirv(&key, dxbc)?);
        if mirrored {
            let object = |s: &&Semantic| s.index == 0 && OBJECT_VECTORS.iter().any(|n| s.name.eq_ignore_ascii_case(n));
            let locations: Vec<u32> = semantics.iter().filter(object).map(|s| s.register).collect();
            passthrough = mirror::negate_z(&passthrough, &locations)?;
        }
        let mut for_naga = nan::hoist(&passthrough);
        spirv::demote_point_size(&mut for_naga);
        let r = wgsl::reflect(&for_naga, group)?;
        let tag = if mirrored { "m" } else { "" };
        let (ok, bad) = (format!("g{group}{tag}.wgsl"), format!("g{group}{tag}.wgsl-err"));
        let cached = |ext: &str| {
            let bytes = self.cache.as_ref()?.get(&key, ext)?;
            String::from_utf8(bytes).ok()
        };
        let wgsl = match (cached(&ok), cached(&bad)) {
            (Some(text), _) => Ok(text),
            (None, Some(why)) => Err(why),
            (None, None) => {
                let w = wgsl::write(&r.module);
                if let Some(c) = &self.cache {
                    match &w {
                        Ok(text) => c.put(&key, &ok, text.as_bytes()),
                        Err(why) => c.put(&key, &bad, why.as_bytes()),
                    }
                }
                w
            }
        };
        let rank = |name: &str| {
            let b = interface::wgsl_binding(name)?;
            r.resources.iter().position(|x| x.binding == b).map(|i| i as u32)
        };
        spirv::rebind(&mut passthrough, group, rank);
        Ok(Stage {
            kind: r.kind,
            group,
            resources: r.resources,
            inputs: r.inputs,
            outputs: r.outputs,
            semantics,
            wgsl,
            spirv: passthrough,
        })
    }
}

//! The Bevy-free result of mapping one Unity material: what `gpu` turns into a Bevy material
//! and what `report` audits. Colours are as Unity stores them (sRGB, HDR allowed); textures are
//! indices into the material library's textures.

pub use super::terrain_layer::{TerrainLayer, TerrainSource};

/// A bound texture and its Unity `_ST` (scale xy, offset zw).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tex {
    pub image: usize,
    pub st: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// Rust/Standard and its variants (Cloth, Wind, Decal...), metallic or specular setup.
    Standard,
    Blend4Way,
    BlendLayer,
    TerrainBlend,
    Foliage,
    Fallback,
}

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Family::Standard => "Rust/Standard",
            Family::Blend4Way => "Blend 4-Way",
            Family::BlendLayer => "Blend Layer",
            Family::TerrainBlend => "Terrain Blend",
            Family::Foliage => "Core/Foliage",
            Family::Fallback => "fallback",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Workflow {
    /// metallic = map.r * metallic, smoothness = map.a * smoothness.
    Metallic { metallic: f32, smoothness: f32 },
    /// F0 = map.rgb * `color` (sRGB), else `color`; smoothness = map.a * smoothness, else
    /// smoothness.
    Specular { color: [f32; 3], smoothness: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Alpha {
    Opaque,
    Mask(f32),
    Blend,
    /// Unity "Transparent": diffuse is premultiplied, specular is not (glass).
    Premultiplied,
    Additive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cull {
    Off,
    Front,
    Back,
}

/// A back face's normal (cull off), per the G-buffer pixel shaders: Rust/Standard `_DoubleSided`
/// negates the whole normal, Core/Foliage `_TwoSided` only the tangent-space z, else the front
/// face's normal stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackNormal {
    Keep,
    Flip,
    FlipZ,
}

/// Unity `_ApplyVertexColor` / `_ApplyVertexAlpha`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum VertexApply {
    #[default]
    Off,
    Albedo(f32),
    Occlusion(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detail {
    pub albedo: Option<Tex>,
    /// `_DetailAlbedoMap_ST` whether or not a map is bound; every detail map uses it.
    pub st: [f32; 4],
    pub normal: Option<Tex>,
    pub normal_scale: f32,
    /// Shares `_MainTex_ST` like Unity's `_DetailMask` (g).
    pub mask: Option<usize>,
    pub color: [f32; 4],
    /// `_DetailBlendType` LERP instead of MULX2.
    pub lerp: bool,
    /// `_DetailBlendFlags`: the terms LERP blends (1 albedo, 2 normal, 4 occlusion, 8 metallic,
    /// 16 smoothness; -1 all).
    pub blend_flags: u32,
    pub uv1: bool,
    pub overlay_metallic: f32,
    pub overlay_smoothness: f32,
    pub occlusion: Option<usize>,
    /// The occlusion map's alpha instead of green (Terrain Blend: the detail albedo's alpha).
    pub occlusion_alpha: bool,
    pub occlusion_strength: f32,
    pub four_way: Option<FourWayDetail>,
}

/// Blend 4-Way's detail layer: weight min(|mask.g * (factor + 1)| ^ falloff, 1), the mask on
/// the detail UV set under `_DetailMask_ST`, and (`_DetailApplyBeforeBlendLayers` 0) applied
/// after the blend layers without its normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FourWayDetail {
    pub mask_st: [f32; 4],
    pub factor: f32,
    pub falloff: f32,
    pub after_layers: bool,
}

/// Vertex channel driving a blend layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    R,
    G,
    B,
    A,
}

/// A height-blended layer: weight from a vertex channel times the height mask's green (see
/// `rust_surface_layers.wesl` `apply_layers`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub albedo: Option<Tex>,
    /// The albedo slot's `_ST` whether or not a map is bound; normal and metal-gloss share it.
    pub st: [f32; 4],
    pub color: [f32; 4],
    /// Blend 4-Way `_AlbedoTintMask`: the tint applies by the albedo map's alpha.
    pub tint_mask: bool,
    pub normal: Option<Tex>,
    pub normal_scale: f32,
    /// (r = metallic, a = smoothness), replacing the sliders.
    pub metal_gloss: Option<Tex>,
    pub metallic: f32,
    pub smoothness: f32,
    /// Unbound = no layer (Unity's black default), unless inverted.
    pub height: Option<Tex>,
    pub invert: bool,
    pub factor: f32,
    pub falloff: f32,
    pub channel: Channel,
    /// Scales the vertex channel (Blend Layer: `_DetailColor` alpha).
    pub weight_scale: f32,
    /// Unity UV sets 0..=3 of the maps and of the height mask.
    pub uv_set: u8,
    pub mask_uv_set: u8,
    /// Blend Layer `_DetailBlendMaskAddLowFreq`.
    pub add_low_freq: bool,
    /// Blend Layer `_DetailBlendOverrideBaseOcclusion`.
    pub occlusion_override: f32,
}

/// Core/Foliage's translucency: `_TranslucencyMap` (rgb colour, a roughness scale) times the
/// linear `_Translucency` colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foliage {
    pub translucency: [f32; 3],
    pub map: Option<usize>,
    /// Bevy diffuse transmission per unit of translucency.
    pub transmission_scale: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub family: Family,
    pub tint: [f32; 4],
    pub albedo: Option<Tex>,
    /// The `_ST` every main map shares (Unity's `TRANSFORM_TEX(uv, _MainTex)`).
    pub main_st: [f32; 4],
    pub normal: Option<usize>,
    pub normal_scale: f32,
    pub workflow: Workflow,
    /// Metallic: (r, a); specular: (rgb, a).
    pub mask: Option<usize>,
    /// Bevy reflectance for the metallic workflow (0.5 = F0 0.04).
    pub reflectance: f32,
    /// Bevy diffuse transmission (foliage).
    pub translucency: f32,
    pub occlusion: Option<usize>,
    pub occlusion_strength: f32,
    pub occlusion_uv1: bool,
    /// How much the occlusion map also darkens reflections (Rust `_EnvReflOcclusionStrength`).
    pub env_occlusion: f32,
    /// Fades reflections that point below the geometric surface (`_EnvReflHorizonFade`).
    pub horizon_fade: f32,
    /// Emission colour as uploaded; `None` without `_EMISSION`.
    pub emission: Option<[f32; 3]>,
    /// `emission` is the serialized [HDR] value, not sRGB-decoded (`standard::emission_color`).
    pub emission_raw: bool,
    pub emission_map: Option<Tex>,
    /// Rust's `_EmissionMask` (r).
    pub emission_mask: Option<Tex>,
    pub emission_uv1: bool,
    /// Rust's `_EmissionFresnel`: (power, invert).
    pub emission_fresnel: Option<(f32, bool)>,
    pub detail: Option<Detail>,
    /// Terrain Blend's secondary detail layer, applied after `detail`.
    pub detail2: Option<Detail>,
    pub terrain_layer: Option<TerrainLayer>,
    pub layers: Vec<Layer>,
    pub foliage: Option<Foliage>,
    pub vertex_color: VertexApply,
    pub vertex_alpha: VertexApply,
    pub alpha: Alpha,
    pub cull: Cull,
    pub back_normal: BackNormal,
    /// Render queue (material override, else shader).
    pub queue: i32,
}

impl Surface {
    pub fn specular(&self) -> bool {
        matches!(self.workflow, Workflow::Specular { .. })
    }

    pub fn new(family: Family) -> Self {
        Self {
            family,
            tint: [1.0; 4],
            albedo: None,
            main_st: [1.0, 1.0, 0.0, 0.0],
            normal: None,
            normal_scale: 1.0,
            workflow: Workflow::Metallic {
                metallic: 0.0,
                smoothness: 0.5,
            },
            mask: None,
            reflectance: 0.5,
            translucency: 0.0,
            occlusion: None,
            occlusion_strength: 1.0,
            occlusion_uv1: false,
            env_occlusion: 0.0,
            horizon_fade: 0.0,
            emission: None,
            emission_raw: false,
            emission_map: None,
            emission_mask: None,
            emission_uv1: false,
            emission_fresnel: None,
            detail: None,
            detail2: None,
            terrain_layer: None,
            layers: Vec::new(),
            foliage: None,
            vertex_color: VertexApply::Off,
            vertex_alpha: VertexApply::Off,
            alpha: Alpha::Opaque,
            cull: Cull::Back,
            back_normal: BackNormal::Keep,
            queue: 2000,
        }
    }

    /// Calls `f` with every texture index the surface samples (repeats possible).
    pub fn for_each_image(&self, f: &mut dyn FnMut(usize)) {
        let tex = |t: &Option<Tex>| t.map(|t| t.image);
        let mut all = vec![
            tex(&self.albedo),
            self.normal,
            self.mask,
            self.occlusion,
            tex(&self.emission_map),
            tex(&self.emission_mask),
        ];
        for d in self.detail.iter().chain(&self.detail2) {
            all.extend([tex(&d.albedo), tex(&d.normal), d.mask, d.occlusion]);
        }
        all.push(self.terrain_layer.and_then(|t| t.mask));
        if let Some(f) = &self.foliage {
            all.push(f.map);
        }
        for l in &self.layers {
            all.extend([
                tex(&l.albedo),
                tex(&l.normal),
                tex(&l.metal_gloss),
                tex(&l.height),
            ]);
        }
        all.into_iter().flatten().for_each(f);
    }
}

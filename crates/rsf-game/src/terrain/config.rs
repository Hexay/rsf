//! The client's terrain look: TerrainConfig `Splats` (tiling, per-biome colour and overlay)
//! and the terrain material's per-layer blend values (`Rust/Standard Terrain`, `_LayerN_*`).
//! Colours are linearised here; the shader works in linear space. Semantics (from
//! `Rust/Standard Terrain`'s G-buffer pass disassembly) live in `assets/shaders/rust_terrain.wesl`.

use crate::material::srgb_to_linear;
use rsf_assets::object::Value;
use rsf_assets::typed::Material;

/// Biomes in TerrainConfig order; the biome texture holds the first four, Jungle is the rest.
pub const BIOMES: [&str; 5] = ["Arid", "Temperate", "Tundra", "Arctic", "Jungle"];
pub const SPLAT_NAMES: [&str; 8] = [
    "Dirt", "Snow", "Sand", "Rock", "Grass", "Forest", "Stones", "Gravel",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiomeLook {
    /// Linear tint multiplied into the layer's albedo.
    pub color: [f32; 3],
    /// Overlay coat: linear rgb, a = strength (0 = off).
    pub overlay: [f32; 4],
    /// Overlay smoothness, normal intensity, blend factor, blend falloff.
    pub overlay_params: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplatLook {
    pub name: String,
    /// Metres per texture repeat.
    pub tiling: f32,
    /// `UVMIXMult`, `UVMIXStart`, `UVMIXDist`: the second, farther tiling and its fade-in.
    pub uvmix: [f32; 3],
    pub biomes: [BiomeLook; 5],
}

/// One layer's `_LayerN_*` values on the terrain material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerBlend {
    pub factor: f32,
    pub falloff: f32,
    pub smoothness: f32,
    pub specular: f32,
    pub metallic: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TerrainLook {
    pub splats: [SplatLook; 8],
    pub layers: [LayerBlend; 8],
    /// `_LayerFallback_*`: linear albedo, smoothness (what shows where no layer wins).
    pub fallback: ([f32; 3], f32),
    pub fallback_metallic: f32,
}

fn linear3(c: [f32; 3]) -> [f32; 3] {
    c.map(srgb_to_linear)
}

impl Default for TerrainLook {
    /// Neutral stand-in until the install's config is read.
    fn default() -> Self {
        let biome = BiomeLook {
            color: [1.0; 3],
            overlay: [1.0, 1.0, 1.0, 0.0],
            overlay_params: [0.0, 1.0, 0.5, 0.5],
        };
        let layer = LayerBlend {
            factor: 4.5,
            falloff: 16.0,
            smoothness: 1.0,
            specular: 0.5,
            metallic: 0.0,
        };
        Self {
            splats: std::array::from_fn(|i| SplatLook {
                name: SPLAT_NAMES[i].into(),
                tiling: 5.0,
                // TerrainConfig.SplatType's defaults.
                uvmix: [0.15, 0.0, 100.0],
                biomes: [biome; 5],
            }),
            layers: [layer; 8],
            fallback: (linear3([0.1; 3]), 0.85),
            fallback_metallic: 0.0,
        }
    }
}

fn float(v: &Value<'_>, path: &str) -> Option<f32> {
    v.path(path).and_then(Value::as_f64).map(|f| f as f32)
}

fn rgba(v: &Value<'_>, path: &str) -> Option<[f32; 4]> {
    let c = v.path(path)?;
    Some([
        float(c, "r")?,
        float(c, "g")?,
        float(c, "b")?,
        float(c, "a")?,
    ])
}

fn biome(splat: &Value<'_>, name: &str) -> Option<BiomeLook> {
    let [r, g, b, _] = rgba(splat, &format!("{name}Color"))?;
    let o = splat.get(&format!("{name}Overlay"))?;
    let [or, og, ob, oa] = rgba(o, "Color")?;
    // Gotcha: the client's upload loop linearises the overlay colours `Get*OverlayConstants`
    // already returned `.linear`: twice (client 26140533, docs/client/FIDELITY.md).
    let [r2, g2, b2] = linear3(linear3([or, og, ob]));
    Some(BiomeLook {
        color: linear3([r, g, b]),
        overlay: [r2, g2, b2, oa],
        overlay_params: [
            float(o, "Smoothness")?,
            float(o, "NormalIntensity")?,
            float(o, "BlendFactor")?,
            float(o, "BlendFalloff")?,
        ],
    })
}

/// The look from a TerrainConfig's fields and its terrain material; None if a field is missing.
pub fn read_look(cfg: &Value<'_>, material: Option<&Material<'_>>) -> Option<TerrainLook> {
    let splats = cfg.get("Splats")?.as_array()?;
    if splats.len() < 8 {
        return None;
    }
    let mut look = TerrainLook::default();
    for (out, s) in look.splats.iter_mut().zip(splats) {
        out.name = s.get("Name").and_then(Value::as_str).unwrap_or("?").into();
        out.tiling = float(s, "SplatTiling")?;
        out.uvmix = [
            float(s, "UVMIXMult")?,
            float(s, "UVMIXStart")?,
            float(s, "UVMIXDist")?,
        ];
        for (b, name) in out.biomes.iter_mut().zip(BIOMES) {
            *b = biome(s, name)?;
        }
    }
    if let Some(m) = material {
        for (i, l) in look.layers.iter_mut().enumerate() {
            let f = |k: &str, d: f32| m.float(&format!("_Layer{i}_{k}")).unwrap_or(d);
            *l = LayerBlend {
                factor: f("Factor", l.factor),
                falloff: f("Falloff", l.falloff),
                smoothness: f("Smoothness", l.smoothness),
                specular: f("SpecularReflectivity", l.specular),
                metallic: f("Metallic", l.metallic),
            };
        }
        look.fallback_metallic = m.float("_LayerFallback_Metallic").unwrap_or(0.0);
        if let Some([r, g, b, _]) = m.color("_LayerFallback_Albedo") {
            look.fallback.0 = linear3([r, g, b]);
        }
        look.fallback.1 = m
            .float("_LayerFallback_Smoothness")
            .unwrap_or(look.fallback.1);
    }
    Some(look)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_look_is_neutral() {
        let l = TerrainLook::default();
        assert_eq!(l.splats[7].name, "Gravel");
        assert_eq!(l.splats[0].biomes[4].color, [1.0; 3]);
        assert!((l.fallback.0[0] - srgb_to_linear(0.1)).abs() < 1e-6);
    }
}

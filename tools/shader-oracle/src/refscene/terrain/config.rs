//! The install's TerrainConfig (found by container path) as the shader globals the client sets
//! from it: TerrainMeta.BindShaderProperties (`Terrain_TexelSize*`, `Splat*_UVMIX`) and the
//! per-splat, per-biome colour/overlay constants (`TerrainConfig.Get*Colors`/`Get*OverlayConstants`),
//! plus its full-quality texture arrays and the terrain material.

use crate::assets::Res;
use crate::scene::Image;
use crate::textures::from_gpu_chain;
use rsf_assets::object::Value;
use rsf_assets::typed::Texture2DArray;
use rsf_assets::{Located, Resolver, assetbundle, behaviour, upload};

const CONFIG_PATH: &str = "assets/content/nature/terrain/config/terrain4.asset";
const BIOMES: [&str; 5] = ["Arid", "Temperate", "Tundra", "Arctic", "Jungle"];
/// `AlbedoArrays[0]`: what the client binds at texture quality 0.
const QUALITY: usize = 0;

/// How the base `Splat*_<Biome>Color` values reach the shader: the client's upload loop
/// linearises them (`Linear`, client 26140533 IL2CPP); `Raw` is a what-if. Overlay colours are
/// linearised twice (`.linear` in TerrainConfig, then again by that loop).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplatColors {
    Linear,
    Raw,
}

pub struct TerrainConfig<'a> {
    pub globals: Vec<(String, [f32; 4])>,
    pub albedo: Image,
    pub normal: Image,
    pub material: Located<'a>,
}

fn float(v: &Value<'_>, path: &str) -> Res<f32> {
    v.path(path)
        .and_then(Value::as_f64)
        .map(|f| f as f32)
        .ok_or_else(|| format!("TerrainConfig: no {path}").into())
}

fn rgba(v: &Value<'_>, path: &str) -> Res<[f32; 4]> {
    let c = v.path(path).ok_or(format!("TerrainConfig: no {path}"))?;
    Ok([
        float(c, "r")?,
        float(c, "g")?,
        float(c, "b")?,
        float(c, "a")?,
    ])
}

fn linear([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let l = crate::values::srgb_to_linear;
    [l(r), l(g), l(b), a]
}

fn reference<'a>(res: &'a Resolver<'a>, at: Located<'a>, v: Option<&Value<'_>>) -> Res<Located<'a>> {
    let r = v.and_then(Value::as_asset_ref).ok_or("TerrainConfig: null reference")?;
    Ok(res.resolve(at.section, r)?.ok_or("TerrainConfig: unresolved reference")?)
}

fn array<'a>(res: &'a Resolver<'a>, at: Located<'a>, list: Option<&Value<'_>>) -> Res<Image> {
    let first = list.and_then(Value::as_array).and_then(|a| a.get(QUALITY));
    let loc = reference(res, at, first)?;
    let a: Texture2DArray = res.typed(loc)?;
    Ok(from_gpu_chain(upload::texture2d_array(&a, res.bundle(loc.section))?))
}

pub fn read<'a>(res: &'a Resolver<'a>, colors: SplatColors) -> Res<TerrainConfig<'a>> {
    let at = assetbundle::find(res, CONFIG_PATH).ok_or(format!("no {CONFIG_PATH}"))?;
    let cfg = behaviour::fields(res, at)?;
    let splats = cfg
        .get("Splats")
        .and_then(Value::as_array)
        .filter(|s| s.len() >= 8)
        .ok_or("TerrainConfig: fewer than 8 splats")?;
    let mut g: Vec<(String, [f32; 4])> = Vec::new();
    let tiling: Vec<f32> = splats
        .iter()
        .map(|s| float(s, "SplatTiling"))
        .collect::<Res<_>>()?;
    let min = tiling.iter().copied().fold(f32::MAX, f32::min);
    g.push(("Terrain_TexelSize".into(), [1.0 / min, 1.0 / min, 0.0, 0.0]));
    for (k, four) in tiling.chunks(4).enumerate() {
        let inv: Vec<f32> = four.iter().map(|t| 1.0 / t).collect();
        g.push((format!("Terrain_TexelSize{k}"), [inv[0], inv[1], inv[2], inv[3]]));
    }
    for (i, s) in splats.iter().take(8).enumerate() {
        let (mult, start, dist) = (
            float(s, "UVMIXMult")?,
            float(s, "UVMIXStart")?,
            float(s, "UVMIXDist")?,
        );
        g.push((format!("Splat{i}_UVMIX"), [mult, start, 1.0 / dist, 0.0]));
        for b in BIOMES {
            let base = rgba(s, &format!("{b}Color"))?;
            let base = match colors {
                SplatColors::Linear => linear(base),
                SplatColors::Raw => base,
            };
            let o = format!("{b}Overlay");
            let p = |k: &str| float(s, &format!("{o}.{k}"));
            g.push((format!("Splat{i}_{b}Color"), base));
            let overlay = linear(linear(rgba(s, &format!("{o}.Color"))?));
            g.push((format!("Splat{i}_{b}OverlayColor"), overlay));
            g.push((
                format!("Splat{i}_{b}OverlayParam"),
                [p("Smoothness")?, p("NormalIntensity")?, p("BlendFactor")?, p("BlendFalloff")?],
            ));
        }
    }
    Ok(TerrainConfig {
        globals: g,
        albedo: array(res, at, cfg.get("AlbedoArrays"))?,
        normal: array(res, at, cfg.get("NormalArrays"))?,
        material: reference(res, at, cfg.get("Material"))?,
    })
}

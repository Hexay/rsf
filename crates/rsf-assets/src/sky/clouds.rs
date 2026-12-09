//! Volumetric clouds (Rust's `VolumeClouds`): the scene component's settings and noise
//! textures, the `VolumeCloudsConfig` / `VolumeCloudsCirrusConfig` assets, and which configs each
//! WeatherPreset lists. Reading only; rsf-game's `sky::clouds` turns them into shader inputs.

use super::gradient::Gradient;
use super::{SCENE, WORLD_SCENE};
use crate::behaviour;
use crate::object::{AssetRef, Value};
use crate::reader::bad;
use crate::resolve::{Located, Resolver, SectionId};
use crate::texture::Texture;
use crate::upload::{GpuFormat, Source, graphics_format, source};
use std::collections::{BTreeMap, HashMap};
use std::io;

/// `VolumeCloudsNoiseLayerConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NoiseLayer {
    pub ceiling: f32,
    pub floor: f32,
    pub frequency: [f32; 2],
    pub offset: [f32; 3],
    pub octaves: i32,
    pub rotation: f32,
    pub exponent: f32,
}

/// `VolumeCloudsWeatherLayerConfig` (`Curl` is unused by the weather kernel).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeatherLayer {
    pub instability: NoiseLayer,
    pub coverage_base: NoiseLayer,
    pub coverage_detail_perlin: NoiseLayer,
    pub coverage_detail_worley: NoiseLayer,
}

/// A cloud or cirrus config: every scalar field by its C# name, plus the structured ones.
#[derive(Debug, Clone, PartialEq)]
pub struct CloudConfig {
    pub name: String,
    pub scalars: BTreeMap<String, f32>,
    pub wind_vector: [f32; 2],
    pub sun_color_scale: Gradient,
    pub moon_color_scale: Gradient,
    pub ambient_color_scale: Gradient,
    pub weather: WeatherLayer,
}

impl CloudConfig {
    /// A scalar field, 0 when absent.
    pub fn f(&self, key: &str) -> f32 {
        self.scalars.get(key).copied().unwrap_or(0.0)
    }
}

/// One WeatherPreset's cloud choices (indices into `CloudData::configs` / `cirrus`) and the
/// overrides it carries (-1 = none).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PresetClouds {
    pub preset: String,
    pub configs: Vec<usize>,
    pub cirrus: Vec<usize>,
    pub sun_color_scale: f32,
    pub moon_color_scale: f32,
    pub atmospheric_haze: f32,
    pub sky_occlusion: f32,
}

#[derive(Debug, Clone)]
pub struct CloudData {
    /// The VolumeClouds component's scalar fields (WeatherTextureScale, GroundRadius, ...).
    pub component: BTreeMap<String, f32>,
    pub configs: Vec<CloudConfig>,
    pub cirrus: Vec<CloudConfig>,
    /// Climate.DefaultCloudConfigs / DefaultCirrusConfigs (null entries dropped).
    pub default_configs: Vec<usize>,
    pub default_cirrus: Vec<usize>,
    /// By Climate.WeatherPresets order.
    pub presets: Vec<PresetClouds>,
    /// The component's noise textures (`DetailNoise` 3D, `BlueNoise`, `CurlNoise`).
    pub detail_noise: Option<(SectionId, i64)>,
    pub blue_noise: Option<(SectionId, i64)>,
}

fn scalars(v: &Value<'_>) -> BTreeMap<String, f32> {
    let Value::Map(map) = v else {
        return BTreeMap::new();
    };
    map.iter()
        .filter_map(|(k, x)| Some((k.to_string(), x.as_f64()? as f32)))
        .collect()
}

fn f(v: Option<&Value<'_>>, k: &str) -> f32 {
    v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn vec_n<const N: usize>(v: Option<&Value<'_>>) -> [f32; N] {
    let keys = ["x", "y", "z", "w"];
    std::array::from_fn(|i| f(v, keys[i]))
}

fn noise(v: Option<&Value<'_>>) -> NoiseLayer {
    NoiseLayer {
        ceiling: f(v, "Ceiling"),
        floor: f(v, "Floor"),
        frequency: vec_n(v.and_then(|v| v.get("Frequency"))),
        offset: vec_n(v.and_then(|v| v.get("Offset"))),
        octaves: f(v, "Octaves") as i32, // as-ok: JSON decode
        rotation: f(v, "Rotation"),
        exponent: f(v, "Exponent"),
    }
}

fn read_config(v: &Value<'_>) -> CloudConfig {
    let w = v.get("WeatherLayer");
    let layer = |k: &str| noise(w.and_then(|w| w.get(k)));
    CloudConfig {
        name: v.get("m_Name").and_then(Value::as_str).unwrap_or("").to_string(),
        scalars: scalars(v),
        wind_vector: vec_n(v.get("WindVector")),
        sun_color_scale: Gradient::read(v.get("SunColorScale")),
        moon_color_scale: Gradient::read(v.get("MoonColorScale")),
        ambient_color_scale: Gradient::read(v.get("AmbientColorScale")),
        weather: WeatherLayer {
            instability: layer("Instability"),
            coverage_base: layer("CoverageBase"),
            coverage_detail_perlin: layer("CoverageDetailPerlin"),
            coverage_detail_worley: layer("CoverageDetailWorley"),
        },
    }
}

/// Configs are shared assets: one entry per resolved object, referenced by index.
struct Interner<'r, 'a, B: AsRef<[u8]>> {
    res: &'r Resolver<'a, B>,
    seen: HashMap<(SectionId, i64), usize>,
    out: Vec<CloudConfig>,
}

impl<B: AsRef<[u8]>> Interner<'_, '_, B> {
    fn add(&mut self, from: SectionId, r: AssetRef) -> io::Result<Option<usize>> {
        let Some(at) = self.res.resolve(from, r)? else {
            return Ok(None);
        };
        let key = (at.section, at.object.path_id);
        if let Some(&i) = self.seen.get(&key) {
            return Ok(Some(i));
        }
        self.out.push(read_config(&behaviour::fields(self.res, at)?));
        self.seen.insert(key, self.out.len() - 1);
        Ok(Some(self.out.len() - 1))
    }

    fn list(&mut self, from: SectionId, v: Option<&Value<'_>>) -> io::Result<Vec<usize>> {
        let refs = v.and_then(Value::as_array).unwrap_or_default();
        let mut out = Vec::new();
        for r in refs.iter().filter_map(Value::as_asset_ref) {
            out.extend(self.add(from, r)?);
        }
        Ok(out)
    }
}

fn texture_ref<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    from: SectionId,
    v: &Value<'_>,
    key: &str,
) -> io::Result<Option<(SectionId, i64)>> {
    let Some(r) = v.get(key).and_then(Value::as_asset_ref) else {
        return Ok(None);
    };
    Ok(res
        .resolve(from, r)?
        .map(|Located { section, object }| (section, object.path_id)))
}

/// A noise texture as linear RGBA8 (Unity row order): every mip, each mip's slices back to back.
#[derive(Debug, Clone)]
pub struct NoiseTexture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mips: Vec<Vec<u8>>,
}

/// Unity Texture3D class id.
const CLASS_TEXTURE3D: i32 = 117;

fn level(n: u32, m: usize) -> u32 {
    (n >> m).max(1)
}

/// One stored slice of `w` x `h` as RGBA8; returns the bytes consumed.
fn decode_slice(f: GpuFormat, src: &[u8], w: u32, h: u32, out: &mut Vec<u8>) -> io::Result<usize> {
    let (wu, hu) = (w as usize, h as usize);
    if f == GpuFormat::Rgba8 {
        let n = wu * hu * 4;
        out.extend_from_slice(src.get(..n).ok_or_else(|| bad("short noise slice"))?);
        return Ok(n);
    }
    let n = f.mip_bytes(w, h);
    let blocks = src.get(..n).ok_or_else(|| bad("short noise slice"))?;
    let mut argb = vec![0u32; wu.next_multiple_of(4) * hu.next_multiple_of(4)];
    let (bw, bh) = (wu.next_multiple_of(4), hu.next_multiple_of(4));
    match f {
        GpuFormat::Bc7 => texture2ddecoder::decode_bc7(blocks, bw, bh, &mut argb),
        GpuFormat::Bc4 => texture2ddecoder::decode_bc4(blocks, bw, bh, &mut argb),
        _ => return Err(bad(format!("noise format {f:?}"))),
    }
    .map_err(|e| bad(format!("noise decode: {e}")))?;
    for y in 0..hu {
        for px in &argb[y * bw..y * bw + wu] {
            out.extend([(px >> 16) as u8, (px >> 8) as u8, *px as u8, (px >> 24) as u8]);
        }
    }
    Ok(n)
}

/// A Texture2D (RGB24/RGBA32) or Texture3D (RGBA8/BC7/BC4) noise texture, decoded to RGBA8.
pub fn noise_texture<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    (section, path_id): (SectionId, i64),
) -> io::Result<NoiseTexture> {
    let o = res.object(section, path_id)?.ok_or_else(|| bad("noise texture vanished"))?;
    let v = res.section(section)?.read(o)?;
    let t = Texture::from_value(&v)?;
    let bytes = t.pixels(res.bundle(section), &v)?;
    let (w, h, d) = (t.width, t.height, t.depth);
    if o.class_id != CLASS_TEXTURE3D {
        let rgba = match source(t.format) {
            Some(Source::Swizzle(s)) => crate::upload::swizzle_rgba8(s, &bytes),
            Some(Source::Pass(GpuFormat::Rgba8)) => bytes.to_vec(),
            _ => return Err(bad(format!("{}: noise format {:?}", t.name, t.format))),
        };
        let top = (w * h * 4) as usize;
        let data = rgba.get(..top).ok_or_else(|| bad(format!("{}: short pixels", t.name)))?;
        return Ok(NoiseTexture { name: t.name, width: w, height: h, depth: 1, mips: vec![data.to_vec()] });
    }
    let id = v.get("m_Format").and_then(Value::as_i64).unwrap_or(0) as i32;
    let (f, _) = graphics_format(id).ok_or_else(|| bad(format!("{}: format {id}", t.name)))?;
    let mut at = 0;
    let mut mips = Vec::new();
    for m in 0..t.mip_count.max(1) as usize {
        let (lw, lh) = (level(w, m), level(h, m));
        let mut out = Vec::new();
        for _ in 0..level(d, m) {
            at += decode_slice(f, bytes.get(at..).unwrap_or_default(), lw, lh, &mut out)?;
        }
        mips.push(out);
    }
    Ok(NoiseTexture { name: t.name, width: w, height: h, depth: d, mips })
}

pub fn load<B: AsRef<[u8]>>(res: &Resolver<'_, B>) -> io::Result<CloudData> {
    let scene = res.cab(SCENE).ok_or_else(|| bad(format!("no section {SCENE:?}")))?;
    let vc = behaviour::in_section(res, scene, &["VolumeClouds"])?;
    let vc = vc.first().ok_or_else(|| bad(format!("{SCENE}: no VolumeClouds")))?;
    let comp = behaviour::fields(res, vc.at)?;
    let mut configs = Interner { res, seen: HashMap::new(), out: Vec::new() };
    let mut cirrus = Interner { res, seen: HashMap::new(), out: Vec::new() };
    let mut default_configs = Vec::new();
    let mut default_cirrus = Vec::new();
    let mut presets = Vec::new();
    if let Some(w) = res.cab(WORLD_SCENE) {
        for b in behaviour::in_section(res, w, &["Climate"])? {
            let v = behaviour::fields(res, b.at)?;
            default_configs = configs.list(w, v.get("DefaultCloudConfigs"))?;
            default_cirrus = cirrus.list(w, v.get("DefaultCirrusConfigs"))?;
            let list = v.get("WeatherPresets").and_then(Value::as_array).unwrap_or_default();
            for r in list.iter().filter_map(Value::as_asset_ref) {
                let Some(at) = res.resolve(w, r)? else { continue };
                let p = behaviour::fields(res, at)?;
                presets.push(PresetClouds {
                    preset: p.get("m_Name").and_then(Value::as_str).unwrap_or("").to_string(),
                    configs: configs.list(at.section, p.get("VolumeCloudsConfigs"))?,
                    cirrus: cirrus.list(at.section, p.get("VolumeCloudsCirrusConfigs"))?,
                    sun_color_scale: f(Some(&p), "VolumeCloudsSunColorScale"),
                    moon_color_scale: f(Some(&p), "VolumeCloudsMoonColorScale"),
                    atmospheric_haze: f(Some(&p), "VolumeCloudsAtmosphericHaze"),
                    sky_occlusion: f(Some(&p), "VolumeCloudsSkyOcclusion"),
                });
            }
        }
    }
    if let Some(r) = comp.get("DefaultConfig").and_then(Value::as_asset_ref) {
        configs.add(vc.at.section, r)?;
    }
    if let Some(r) = comp.get("DefaultCirrusConfig").and_then(Value::as_asset_ref) {
        cirrus.add(vc.at.section, r)?;
    }
    Ok(CloudData {
        component: scalars(&comp),
        detail_noise: texture_ref(res, vc.at.section, &comp, "DetailNoise")?,
        blue_noise: texture_ref(res, vc.at.section, &comp, "BlueNoise")?,
        configs: configs.out,
        cirrus: cirrus.out,
        default_configs,
        default_cirrus,
        presets,
    })
}

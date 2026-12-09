//! A scene's Rust terrain decoded to `.map` layers: `TerrainMeta`, its `Terrain*Map` textures and
//! the Unity TerrainData behind it. Hand-made scenes (CraggyIsland, the benchmark scenes) carry
//! their terrain this way instead of a `.map`; the layer encodings match a procedural map's.

use crate::behaviour::{self, Behaviour};
use crate::object::{self, Value};
use crate::reader::bad;
use crate::resolve::{Located, Resolver, SectionId};
use crate::scene;
use crate::texture::{Format, Texture};
use crate::transform::xyz;
use std::io;

const SCRIPTS: &[&str] = &[
    "TerrainMeta",
    "TerrainHeightMap",
    "TerrainSplatMap",
    "TerrainBiomeMap",
    "TerrainTopologyMap",
    "TerrainAlphaMap",
];

/// Unity `TextureFormat.RG32` (GraphicsFormat R16G16_UNorm); `Format` doesn't name it.
const RG32: i32 = 72;

/// A `.map` height sample is `MAP_BASE + s / 32766 * MAP_RANGE` metres.
const MAP_BASE: f32 = -500.0;
const MAP_RANGE: f32 = 1000.0;

/// TerrainData fields this never needs; skipping them avoids building millions of values.
const PRUNE: &[&str] = &[
    "m_DetailDatabase",
    "m_PrecomputedError",
    "m_MinMaxPatchHeights",
    "m_Holes",
    "m_HolesLOD",
    "m_PreloadShaders",
];

pub struct SceneTerrain {
    pub data_name: String,
    /// World position of the terrain's min corner (a Unity Terrain's origin).
    pub position: [f32; 3],
    /// TerrainData size: x and z extent, y = height range.
    pub size: [f32; 3],
    pub heightmap_res: usize,
    pub alphamap_res: usize,
    /// `.map` layer name and bytes in that layer's file encoding; heights are re-based from the
    /// terrain's own `position.y`/`size.y` to the map range. A map whose texture is unassigned
    /// has no layer, as vanilla then leaves that map at its defaults.
    pub layers: Vec<(&'static str, Vec<u8>)>,
}

/// The terrain of the scene in `scene` (e.g. the `BuildPlayer-MonumentBenchmark` section).
pub fn load<B: AsRef<[u8]>>(res: &Resolver<'_, B>, scene: SectionId) -> io::Result<SceneTerrain> {
    let found = behaviour::in_section(res, scene, SCRIPTS)?;
    let by = |name: &str| {
        found
            .iter()
            .find(|b| b.script.rsplit('.').next() == Some(name))
    };
    let meta = by("TerrainMeta").ok_or_else(|| bad("scene has no TerrainMeta"))?;
    let fields = behaviour::fields(res, meta.at)?;
    let data_ref = fields
        .get("terrainData")
        .and_then(Value::as_asset_ref)
        .ok_or_else(|| bad("TerrainMeta has no terrainData"))?;
    let data_at = res
        .resolve(meta.at.section, data_ref)?
        .ok_or_else(|| bad("TerrainMeta.terrainData doesn't resolve"))?;
    let section = res.section(data_at.section)?;
    let data = object::read_pruned(&section.data, &section.sf, data_at.object, PRUNE)?;

    let int = |p: &str| data.path(p).and_then(Value::as_i64).unwrap_or(0) as usize;
    let heightmap_res = int("m_Heightmap.m_Resolution");
    let alphamap_res = int("m_SplatDatabase.m_AlphamapResolution");
    let scale = xyz(data.path("m_Heightmap.m_Scale"));
    let span = heightmap_res.saturating_sub(1) as f32;
    let go = fields
        .get("m_GameObject")
        .and_then(Value::as_asset_ref)
        .and_then(|r| res.resolve(meta.at.section, r).ok().flatten())
        .ok_or_else(|| bad("TerrainMeta has no GameObject"))?;
    let pose = scene::world_pose(res, scene::transform_of(res, go)?)?;
    let size = [scale[0] * span, scale[1], scale[2] * span];
    if pose.position[0] != -size[0] / 2.0 || pose.position[2] != -size[2] / 2.0 {
        return Err(bad(format!(
            "terrain at {:?} isn't centred on the origin like a map",
            pose.position
        )));
    }
    let rebase = |shorts: Vec<u8>| rebase_heights(&shorts, pose.position[1], size[1]);

    let heights = data
        .path("m_Heightmap.m_Heights")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("TerrainData has no m_Heights"))?;
    let mut layers = vec![(
        "terrain",
        rebase(
            heights
                .iter()
                .flat_map(|h| (h.as_i64().unwrap_or(0) as i16).to_le_bytes())
                .collect(),
        ),
    )];
    let read = |script: &str, field: &str, want: usize| -> io::Result<Option<Pixels>> {
        match by(script) {
            Some(b) => texture(res, b, field, want),
            None => Ok(None),
        }
    };
    if let Some(p) = read("TerrainHeightMap", "HeightTexture", heightmap_res)? {
        layers.push(("height", rebase(p.height()?)));
    }
    let splat0 = read("TerrainSplatMap", "SplatTexture0", alphamap_res)?;
    let splat1 = read("TerrainSplatMap", "SplatTexture1", alphamap_res)?;
    if splat0.is_some() || splat1.is_some() {
        layers.push(("splat", splat(alphamap_res, splat0, splat1)?));
    }
    if let Some(p) = read("TerrainBiomeMap", "BiomeTexture", alphamap_res)? {
        layers.push(("biome", p.biome()?));
    }
    if let Some(p) = read("TerrainTopologyMap", "TopologyTexture", alphamap_res)? {
        layers.push(("topology", p.color32()?.into_iter().flatten().collect()));
    }
    if let Some(p) = read("TerrainAlphaMap", "AlphaTexture", alphamap_res)? {
        layers.push(("alpha", p.color32()?.into_iter().map(|c| c[3]).collect()));
    }
    Ok(SceneTerrain {
        data_name: data
            .get("m_Name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        position: pose.position,
        size,
        heightmap_res,
        alphamap_res,
        layers,
    })
}

/// Mip 0 of a square texture, rows bottom-first (Unity order = a `.map` layer's south-first rows).
struct Pixels {
    name: String,
    format: Format,
    data: Vec<u8>,
}

fn texture<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    b: &Behaviour<'_>,
    field: &str,
    want: usize,
) -> io::Result<Option<Pixels>> {
    let v = behaviour::fields(res, b.at)?;
    let Some(r) = v.get(field).and_then(Value::as_asset_ref) else {
        return Ok(None);
    };
    if r.is_null() {
        return Ok(None);
    }
    let at: Located<'_> = res
        .resolve(b.at.section, r)?
        .ok_or_else(|| bad(format!("{}.{field} doesn't resolve", b.script)))?;
    let tv = res.section(at.section)?.read(at.object)?;
    let tex = Texture::from_value(&tv)?;
    // port: Terrain*Map.Setup — a texture whose size isn't the map's resolution is rejected.
    if tex.width as usize != want || tex.height as usize != want {
        return Err(bad(format!(
            "{} is {}x{}, the terrain wants {want}",
            tex.name, tex.width, tex.height
        )));
    }
    let bpp = match tex.format {
        Format::Rgba32 | Format::Argb32 | Format::Bgra32 | Format::Other(RG32) => 4,
        Format::Rgb24 => 3,
        f => return Err(bad(format!("{}: unsupported format {}", tex.name, f.label()))),
    };
    let all = tex.pixels(res.bundle(at.section), &tv)?;
    let len = want * want * bpp;
    let data = all
        .get(..len)
        .ok_or_else(|| bad(format!("{}: {} bytes, mip 0 needs {len}", tex.name, all.len())))?
        .to_vec();
    Ok(Some(Pixels {
        name: tex.name,
        format: tex.format,
        data,
    }))
}

impl Pixels {
    /// Unity `GetPixels32` order: r, g, b, a.
    fn color32(&self) -> io::Result<Vec<[u8; 4]>> {
        let px = |n: usize| self.data.chunks_exact(n);
        Ok(match self.format {
            Format::Rgba32 => px(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(),
            Format::Argb32 => px(4).map(|c| [c[1], c[2], c[3], c[0]]).collect(),
            Format::Bgra32 => px(4).map(|c| [c[2], c[1], c[0], c[3]]).collect(),
            Format::Rgb24 => px(3).map(|c| [c[0], c[1], c[2], 255]).collect(),
            f => return Err(bad(format!("{}: no Color32 view of {}", self.name, f.label()))),
        })
    }

    /// port: TerrainHeightMap.Setup — RG32 keeps R as unorm16, else BitUtility.DecodeShort(r, b).
    fn height(&self) -> io::Result<Vec<u8>> {
        if self.format == Format::Other(RG32) {
            return Ok(self
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|c| {
                    let f = u16::from_le_bytes([c[0], c[1]]) as f32 * (1.0 / 65535.0);
                    ((f * 32766.0 + 0.5) as i16).to_le_bytes() // as-ok: f in [0, 1]
                })
                .collect());
        }
        Ok(self.color32()?.into_iter().flat_map(|c| [c[0], c[2]]).collect())
    }

    /// port: TerrainBiomeMap.Setup — four planes from RGBA, the fifth is what they leave of 255.
    fn biome(&self) -> io::Result<Vec<u8>> {
        let px = self.color32()?;
        let mut out = Vec::with_capacity(px.len() * 5);
        for plane in 0..5 {
            out.extend(px.iter().map(|c| match plane {
                4 => 255u8
                    .wrapping_sub(c[0])
                    .wrapping_sub(c[1])
                    .wrapping_sub(c[2])
                    .wrapping_sub(c[3]),
                p => c[p],
            }));
        }
        Ok(out)
    }
}

/// i16 LE heights over `base + [0, range]` metres to the map's encoding.
fn rebase_heights(shorts: &[u8], base: f32, range: f32) -> Vec<u8> {
    shorts
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|c| {
            let y = base + i16::from_le_bytes([c[0], c[1]]) as f32 / 32766.0 * range;
            let s = ((y - MAP_BASE) / MAP_RANGE * 32766.0).round();
            (s.clamp(0.0, 32766.0) as i16).to_le_bytes() // as-ok: clamped
        })
        .collect()
}

/// port: TerrainSplatMap.Setup — eight planes, RGBA of SplatTexture0 then SplatTexture1.
fn splat(res: usize, a: Option<Pixels>, b: Option<Pixels>) -> io::Result<Vec<u8>> {
    let mut out = vec![0u8; 8 * res * res];
    for (half, tex) in [a, b].into_iter().enumerate() {
        let Some(tex) = tex else { continue };
        for (i, c) in tex.color32()?.into_iter().enumerate() {
            for ch in 0..4 {
                out[(half * 4 + ch) * res * res + i] = c[ch];
            }
        }
    }
    Ok(out)
}

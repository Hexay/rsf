//! The terrain heightmap and vanilla's bilinear height query.

use std::sync::Arc;

use crate::math::cast::MonoClamp;

use rsf_physics::terrain::deep_sea;

/// `terrainData.size.y` (TerrainGenerator.cs:39).
pub const TERRAIN_HEIGHT: f32 = 1000.0;
/// `TerrainMeta.Position.y` [inferred: vanilla 1000/12345 heights decode to -50..+51 m, the same
/// range as its prefabs' y].
pub const TERRAIN_Y: f32 = -500.0;
/// `BitUtility.Short2Float` scale (Facepunch.System).
const SHORT_TO_FLOAT: f32 = 3.051944e-5;

/// What [`sample`]'s panic starts with.
pub const NO_SAMPLES: &str = "no terrain sample";

/// `data[i]`, with a panic `vector::world_size` can tell from a port's own.
#[inline]
pub(super) fn sample<T: Copy>(data: &[T], i: usize) -> T {
    match data.get(i) {
        Some(&v) => v,
        None => no_sample(i, data.len()),
    }
}

#[cold]
fn no_sample(i: usize, len: usize) -> ! {
    panic!("{NO_SAMPLES} {i} of {len}")
}

#[derive(Debug, Clone)]
pub struct HeightMap {
    size: f32,
    res: usize,
    /// Row-major, `z * res + x`, as `TerrainHeightMap.src`.
    data: Arc<Vec<i16>>,
    /// `deepSeaHeights`, written only through `deep_sea_terrain::publish`.
    deep_sea: Arc<Vec<i16>>,
}

impl HeightMap {
    /// `None` unless `data` is a non-empty square.
    pub fn new(size: u32, res: usize, data: Vec<i16>) -> Option<Self> {
        (res >= 2 && data.len() == res * res).then(|| Self {
            size: size as f32,
            res,
            data: Arc::new(data),
            deep_sea: deep_sea::floor_layer(res),
        })
    }

    pub fn deep_sea(&self) -> &Arc<Vec<i16>> {
        &self.deep_sea
    }

    /// Replaces `deepSeaHeights` (ignored unless `res`²).
    pub fn set_deep_sea(&mut self, data: Arc<Vec<i16>>) {
        if data.len() == self.data.len() {
            self.deep_sea = data;
        }
    }

    /// The `.map` "height" layer: little-endian shorts, resolution recovered from the length.
    pub fn from_layer(size: u32, bytes: &[u8]) -> Option<Self> {
        let res = rsf_map::square_res(bytes.len(), 2)?;
        let data = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect();
        Self::new(size, res, data)
    }

    /// A map of another size whose samples nobody recorded: reading one panics with [`NO_SAMPLES`].
    pub fn without_samples(&self, size: u32) -> Self {
        Self { size: size as f32, res: self.res, data: Arc::default(), deep_sea: self.deep_sea.clone() }
    }

    pub fn res(&self) -> usize {
        self.res
    }

    pub fn size(&self) -> f32 {
        self.size
    }

    /// port: TerrainMeta.NormalizeX
    /// inlines: TerrainMeta.get_Position, TerrainMeta.get_OneOverSize
    #[crate::probe::hit(vector = super::terrain_meta_port::normalize_x)]
    pub fn normalize(&self, v: f32) -> f32 {
        // (x - Position.x) * OneOverSize.x
        ((f64::from(v) - f64::from(self.size * -0.5)) * f64::from(1.0 / self.size)) as f32
    }

    /// port: TerrainHeightMapJobs.HeightMapData.GetHeight01(Vector2,ReadOnly,int)
    #[crate::probe::hit]
    pub fn height01(&self, u: f32, v: f32) -> f32 {
        self.height01_in(&self.data, u, v)
    }

    fn height01_in(&self, data: &[i16], u: f32, v: f32) -> f32 {
        let last = self.res - 1;
        let fx = u * last as f32;
        let fz = v * last as f32;
        let (ix, iz) = (crate::math::cast::f32_i32(fx), crate::math::cast::f32_i32(fz));
        let tx = (fx - ix as f32).mono_clamp(0.0, 1.0);
        let tz = (fz - iz as f32).mono_clamp(0.0, 1.0);
        let x = ix.mono_clamp(0, last as i32) as usize;
        let z = iz.mono_clamp(0, last as i32) as usize;
        let dx = usize::from(fx < last as f32);
        let dz = if fz < last as f32 { self.res } else { 0 };
        let i = z * self.res + x;
        // Mono: each statement in double, narrowed once (the bottom row is never stored)
        let h = |i: usize| f64::from(f32::from(sample(data, i)) * SHORT_TO_FLOAT);
        let (tx, tz) = (f64::from(tx), f64::from(tz));
        let top = f64::from(((h(i + dx) - h(i)) * tx + h(i)) as f32);
        (((h(i + dz + dx) - h(i + dz)) * tx + h(i + dz) - top) * tz + top) as f32
    }

    /// port: TerrainHeightMap.GetHeight(Vector3) — world x/z in, world y out; inside the deep sea
    /// over `deepSeaHeights` (rsf_physics::terrain::deep_sea).
    #[crate::probe::hit]
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let h01 = match deep_sea::normalize(x, z) {
            Some((u, v)) => self.height01_in(&self.deep_sea, u, v),
            None => {
                let t = super::terrain_meta_port::TerrainMeta::new(self.size);
                self.height01(self.normalize(x).mono_clamp(0.0, 1.0), super::terrain_meta_port::normalize_z(&t, z).mono_clamp(0.0, 1.0))
            }
        };
        (f64::from(TERRAIN_Y) + f64::from(h01) * f64::from(TERRAIN_HEIGHT)) as f32
    }

    /// port: TerrainHeightMap.HeightMapQueryStructure.GetHeightFromUV — `HeightMapData.GetHeight01` as
    /// Burst runs it (f32 per op, unlike the managed [`Self::height01`]), then `HeightOffset + h · HeightScale`.
    #[crate::probe::hit]
    pub fn height_from_uv(&self, u: f32, v: f32) -> f32 {
        TERRAIN_Y + self.bilinear01_f32(u, v, true) * TERRAIN_HEIGHT
    }

    /// port: TerrainWaterMap.WaterMapQueryStructure.GetHeightFast — the mainland water layer by uv
    /// (Burst, f32 per op; fractions unclamped).
    #[crate::probe::hit]
    pub fn water_height_fast(&self, u: f32, v: f32) -> f32 {
        TERRAIN_Y + self.bilinear01_f32(u, v, false) * TERRAIN_HEIGHT
    }

    /// port: TerrainWaterMapJobs.GetHeightByUVJobIndirect.Execute — one point; Burst `FloatMode.Fast`, its AVX2 code's fused order.
    #[crate::probe::hit]
    pub fn water_height_by_uv(&self, u: f32, v: f32) -> f32 {
        let last = self.res as i32 - 1;
        let (fx, fz) = (u * last as f32, v * last as f32);
        let cell = |f: f32| crate::math::cast::f32_i32(f).mono_clamp(0, last);
        let (x0, z0) = (cell(fx), cell(fz));
        let (x1, z1) = ((x0 + 1).min(last), (z0 + 1).min(last));
        let (tx, tz) = ((fx - x0 as f32).mono_clamp(0.0, 1.0), (fz - z0 as f32).mono_clamp(0.0, 1.0));
        let raw = |x: i32, z: i32| f32::from(sample(&self.data, (z * self.res as i32 + x) as usize));
        let row = |z: i32| {
            let left = raw(x0, z) * SHORT_TO_FLOAT;
            raw(x1, z).mul_add(SHORT_TO_FLOAT, -left).mul_add(tx, left)
        };
        let top = row(z0);
        (row(z1) - top).mul_add(tz, top).mul_add(TERRAIN_HEIGHT, TERRAIN_Y)
    }

    /// The `uv · (res − 1)` bilinear `GetHeight01` and `GetHeightFast` share; `clamp01` clamps the fractions.
    fn bilinear01_f32(&self, u: f32, v: f32, clamp01: bool) -> f32 {
        let last = self.res as i32 - 1;
        let (fx, fz) = (u * last as f32, v * last as f32);
        let (ix, iz) = (crate::math::cast::f32_i32(fx), crate::math::cast::f32_i32(fz));
        let (mut tx, mut tz) = (fx - ix as f32, fz - iz as f32);
        if clamp01 {
            (tx, tz) = (tx.mono_clamp(0.0, 1.0), tz.mono_clamp(0.0, 1.0));
        }
        let (x, z) = (ix.mono_clamp(0, last), iz.mono_clamp(0, last));
        let dx = i32::from(fx < last as f32);
        let dz = if fz < last as f32 { self.res as i32 } else { 0 };
        let i = z * self.res as i32 + x;
        let h = |i: i32| f32::from(sample(&self.data, i as usize)) * SHORT_TO_FLOAT;
        let top = (h(i + dx) - h(i)) * tx + h(i);
        ((h(i + dz + dx) - h(i + dz)) * tx + h(i + dz) - top) * tz + top
    }

    /// port: TerrainWaterMap.GetHeight(Vector3) over the "water" layer; `DeepSeaDepth` (the sea
    /// floor) inside the deep sea.
    #[crate::probe::hit]
    pub fn water_height(&self, x: f32, z: f32) -> f32 {
        if deep_sea::contains(x, 0.0, z) {
            return deep_sea::FLOOR_DEPTH;
        }
        let last = self.res - 1;
        let (fx, fz) = (self.normalize(x) * last as f32, self.normalize(z) * last as f32);
        let cell = |f: f32| crate::math::cast::f32_i32(f).mono_clamp(0, last as i32) as usize;
        let (x0, z0) = (cell(fx), cell(fz));
        let (x1, z1) = ((x0 + 1).min(last), (z0 + 1).min(last));
        let h = |x: usize, z: usize| f32::from(sample(&self.data, z * self.res + x)) * SHORT_TO_FLOAT;
        let lerp = crate::math::mathf::lerp;
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let h01 = lerp(lerp(h(x0, z0), h(x1, z0), tx), lerp(h(x0, z1), h(x1, z1), tx), tz);
        // Mono: in double, narrowed once
        (f64::from(TERRAIN_Y) + f64::from(h01) * f64::from(TERRAIN_HEIGHT)) as f32
    }
}

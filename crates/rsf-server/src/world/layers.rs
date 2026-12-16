//! The `.map` splat, biome and topology layers with `TerrainMeta`'s queries. Every layer is
//! plane-major `(plane * res + z) * res + x` (`TerrainMap.FromByteArray` is a raw copy), and the
//! resolution (`alphamapResolution`) is recovered from the byte length.

mod axis;

use rsf_map::biome_planes;

use super::height::sample;
use crate::math::cast::MonoClamp;

pub use axis::Axis;
use crate::Error;

/// `TerrainBiomeMap.num`: `TerrainBiome.COUNT`. A pre-jungle 4-plane layer leaves plane 4 zero.
pub const BIOME_PLANES: usize = 5;
/// `TerrainSplatMap.num`: `TerrainSplat.COUNT` (the procgen config's eight splats).
pub const SPLAT_PLANES: usize = 8;

/// port: TerrainMap.Index
#[crate::probe::hit]
pub fn index(res: usize, normalized: f32) -> usize {
    crate::math::cast::f32_i32(normalized * res as f32).mono_clamp(0, res as i32 - 1) as usize
}

/// port: BitUtility.Byte2Float
#[crate::probe::hit]
fn byte_to_float(b: i32) -> f32 {
    b as f32 * 0.003_921_569
}

/// `Mathf.IsPowerOfTwo`, restricted to masks `TypeToIndex` can resolve.
fn single_bit(mask: i32) -> Option<usize> {
    (mask > 0 && mask & (mask - 1) == 0).then(|| mask.trailing_zeros() as usize)
}

#[derive(Debug, Clone)]
pub struct TopologyMap {
    res: usize,
    data: Vec<i32>,
}

impl TopologyMap {
    pub fn new(res: usize, data: Vec<i32>) -> Option<Self> {
        (res > 0 && data.len() == res * res).then_some(Self { res, data })
    }

    /// The "topology" layer: one little-endian `int` per texel.
    pub fn from_layer(bytes: &[u8]) -> Option<Self> {
        let res = rsf_map::square_res(bytes.len(), 4)?;
        let data = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes(*b))
            .collect();
        Self::new(res, data)
    }

    pub fn res(&self) -> usize {
        self.res
    }

    /// port: TerrainTopologyMap.GetTopology(int,int)
    #[crate::probe::hit]
    pub fn topology_at(&self, x: usize, z: usize) -> i32 {
        sample(&self.data, z * self.res + x)
    }

    /// port: TerrainTopologyMap.GetTopology(float,float)
    #[crate::probe::hit]
    pub fn topology(&self, norm_x: f32, norm_z: f32) -> i32 {
        self.topology_at(index(self.res, norm_x), index(self.res, norm_z))
    }

    /// port: TerrainTopologyMapJobUtil.GetTopologyRadius(ReadOnly,int,float,float,float,float) — every texel within `radius`, where
    /// the distance is in texels but compared against metres squared (vanilla's).
    #[crate::probe::hit]
    pub fn topology_radius(&self, norm_x: f32, norm_z: f32, one_over_size: f32, radius: f32) -> i32 {
        let n = one_over_size * radius;
        let (xm, zm) = (index(self.res, norm_x), index(self.res, norm_z));
        let (x0, x1) = (index(self.res, norm_x - n), index(self.res, norm_x + n));
        let (z0, z1) = (index(self.res, norm_z - n), index(self.res, norm_z + n));
        let mut out = 0;
        for z in z0..=z1 {
            let dz = z as i32 - zm as i32;
            for x in x0..=x1 {
                let dx = x as i32 - xm as i32;
                if ((dx * dx + dz * dz) as f32) <= radius * radius {
                    out |= self.topology_at(x, z);
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct BiomeMap {
    res: usize,
    data: Vec<u8>,
}

impl BiomeMap {
    /// `data` holds up to [`BIOME_PLANES`] planes of `res * res`; missing planes are zero.
    pub fn new(res: usize, mut data: Vec<u8>) -> Option<Self> {
        let plane = res * res;
        if res == 0 || !data.len().is_multiple_of(plane) || data.len() > BIOME_PLANES * plane {
            return None;
        }
        data.resize(BIOME_PLANES * plane, 0);
        Some(Self { res, data })
    }

    pub fn from_layer(bytes: &[u8]) -> Option<Self> {
        let (_, res) = biome_planes(bytes.len())?;
        Self::new(res, bytes.to_vec())
    }

    fn texel(&self, plane: usize, x: usize, z: usize) -> u8 {
        sample(&self.data, (plane * self.res + z) * self.res + x)
    }

    /// port: TerrainBiomeMap.GetBiomeMaxIndex(int,int,int) — ties go to the later plane, so an
    /// all-zero texel reports the last plane in `mask`.
    #[crate::probe::hit]
    pub fn max_index_at(&self, x: usize, z: usize, mask: i32) -> usize {
        let mut best = 0u8;
        let mut result = 0;
        for i in 0..BIOME_PLANES {
            if (1 << i) & mask != 0 && self.texel(i, x, z) >= best {
                best = self.texel(i, x, z);
                result = i;
            }
        }
        result
    }

    /// port: TerrainBiomeMap.GetBiomeMaxType(float,float,int)
    #[crate::probe::hit]
    pub fn max_type(&self, norm_x: f32, norm_z: f32, mask: i32) -> i32 {
        let (x, z) = (index(self.res, norm_x), index(self.res, norm_z));
        1 << self.max_index_at(x, z, mask)
    }

    /// port: TerrainBiomeMap.GetBiome(int,int,int)
    #[crate::probe::hit]
    pub fn biome_at(&self, x: usize, z: usize, mask: i32) -> f32 {
        if let Some(i) = single_bit(mask) {
            return if i < BIOME_PLANES {
                byte_to_float(i32::from(self.texel(i, x, z)))
            } else {
                0.0
            };
        }
        let sum: i32 = (0..BIOME_PLANES)
            .filter(|i| (1 << i) & mask != 0)
            .map(|i| i32::from(self.texel(i, x, z)))
            .sum();
        byte_to_float(sum).mono_clamp(0.0, 1.0)
    }

    /// port: TerrainBiomeMap.GetBiome(float,float,int)
    #[crate::probe::hit]
    pub fn biome(&self, norm_x: f32, norm_z: f32, mask: i32) -> f32 {
        self.biome_at(index(self.res, norm_x), index(self.res, norm_z), mask)
    }
}

#[derive(Debug, Clone)]
pub struct SplatMap {
    res: usize,
    data: Vec<u8>,
}

impl SplatMap {
    pub fn new(res: usize, data: Vec<u8>) -> Option<Self> {
        (res > 0 && data.len() == SPLAT_PLANES * res * res).then_some(Self { res, data })
    }

    pub fn from_layer(bytes: &[u8]) -> Option<Self> {
        let res = rsf_map::square_res(bytes.len(), SPLAT_PLANES)?;
        Self::new(res, bytes.to_vec())
    }

    fn texel(&self, plane: usize, x: usize, z: usize) -> u8 {
        sample(&self.data, (plane * self.res + z) * self.res + x)
    }

    /// port: TerrainSplatMap.GetSplat(int,int,int) — a single unknown bit (vanilla throws) is 0.
    #[crate::probe::hit]
    pub fn splat_at(&self, x: usize, z: usize, mask: i32) -> f32 {
        if let Some(i) = single_bit(mask) {
            return if i < SPLAT_PLANES {
                byte_to_float(i32::from(self.texel(i, x, z)))
            } else {
                0.0
            };
        }
        let sum: i32 = (0..SPLAT_PLANES)
            .filter(|i| (1 << i) & mask != 0)
            .map(|i| i32::from(self.texel(i, x, z)))
            .sum();
        byte_to_float(sum).mono_clamp(0.0, 1.0)
    }

    /// port: TerrainSplatMap.GetSplat(float,float,int) — bilinear over texel corners (`res - 1`).
    #[crate::probe::hit]
    pub fn splat(&self, norm_x: f32, norm_z: f32, mask: i32) -> f32 {
        self.splat_axes(self.axis(norm_x), self.axis(norm_z), mask)
    }

    /// port: TerrainSplatMap.GetSplatMaxIndex(int,int,int)
    #[crate::probe::hit]
    pub fn max_index_at(&self, x: usize, z: usize, mask: i32) -> usize {
        let mut best = 0u8;
        let mut result = 0;
        for i in 0..SPLAT_PLANES {
            if (1 << i) & mask != 0 && self.texel(i, x, z) >= best {
                best = self.texel(i, x, z);
                result = i;
            }
        }
        result
    }

    /// port: TerrainSplatMap.GetSplatMaxIndex(float,float,int)
    #[crate::probe::hit]
    pub fn max_index(&self, norm_x: f32, norm_z: f32, mask: i32) -> usize {
        self.max_index_at(index(self.res, norm_x), index(self.res, norm_z), mask)
    }

    /// port: TerrainSplatMap.GetSplatMaxType(float,float,int)
    #[crate::probe::hit]
    pub fn max_type(&self, norm_x: f32, norm_z: f32, mask: i32) -> i32 {
        let (x, z) = (index(self.res, norm_x), index(self.res, norm_z));
        1 << self.max_index_at(x, z, mask)
    }
}

/// `TerrainMeta`'s topology/biome/splat maps plus the world size they normalise against (a
/// resource too, for the queries outside the spawn handler).
#[derive(Debug, Clone, bevy_ecs::prelude::Resource)]
pub struct TerrainLayers {
    pub size: f32,
    pub topology: TopologyMap,
    pub biome: BiomeMap,
    pub splat: SplatMap,
    /// `TerrainMeta.WaterMap` (the "water" layer).
    pub water: Option<super::HeightMap>,
}

impl TerrainLayers {
    pub fn from_map(map: &rsf_map::Map) -> Result<Self, Error> {
        let layer = |name: &str| {
            map.layer(name)
                .ok_or_else(|| format!("map has no {name} layer"))
        };
        Ok(Self {
            size: map.world.size as f32,
            topology: TopologyMap::from_layer(layer("topology")?).ok_or("bad topology layer")?,
            biome: BiomeMap::from_layer(layer("biome")?).ok_or("bad biome layer")?,
            splat: SplatMap::from_layer(layer("splat")?).ok_or("bad splat layer")?,
            water: map.layer("water").and_then(|b| super::HeightMap::from_layer(map.world.size, b)),
        })
    }

    /// See [`super::HeightMap::without_samples`].
    pub fn without_samples(&self, size: u32) -> Self {
        Self {
            size: size as f32,
            topology: TopologyMap { res: self.topology.res, data: Vec::new() },
            biome: BiomeMap { res: self.biome.res, data: Vec::new() },
            splat: SplatMap { res: self.splat.res, data: Vec::new() },
            water: self.water.as_ref().map(|w| w.without_samples(size)),
        }
    }

    /// port: TerrainMeta.NormalizeX
    /// inlines: TerrainMeta.get_Position, TerrainMeta.get_OneOverSize
    #[crate::probe::hit]
    pub fn normalize(&self, v: f32) -> f32 {
        (v+ self.size * 0.5) / self.size
    }

    /// port: WaterLevel.GetWaterLevel (waves false) — the water map, raised to the ocean at
    /// rest over Ocean | Oceanside (topology mask 384).
    #[crate::probe::hit]
    pub fn water_level(&self, x: f32, z: f32) -> f32 {
        let level = self.water.as_ref().map_or(super::height::TERRAIN_Y, |m| m.water_height(x, z));
        let ocean = self.topology.topology(self.normalize(x), self.normalize(z)) & 384 != 0;
        if level < 0.0 && ocean { level.max(0.0) } else { level }
    }
}

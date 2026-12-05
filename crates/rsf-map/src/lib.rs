//! Rust `.map` reader; byte layout and layer table in README.md.

mod biome;
mod error;
mod lz4stream;
mod reader;
mod world;

#[cfg(test)]
mod tests;

pub use biome::biome_max_type;
pub use error::{Error, Result};
pub use world::{MapLayer, Path, Prefab, Vec3, WorldData};

use reader::Reader;

#[derive(Debug)]
pub struct Map {
    pub version: u32,
    pub timestamp_ms: i64,
    pub world: WorldData,
    payload: Vec<u8>,
}

impl Map {
    /// A prefab-less map from raw layers, e.g. a bundle scene's `TerrainMeta` (rsf-assets `terrain_meta`).
    pub fn from_layers<S: Into<String>>(size: u32, layers: impl IntoIterator<Item = (S, Vec<u8>)>) -> Map {
        let mut payload = Vec::new();
        let maps = layers
            .into_iter()
            .map(|(name, data)| {
                let start = payload.len();
                payload.extend_from_slice(&data);
                MapLayer { name: name.into(), range: start..payload.len() }
            })
            .collect();
        let world = WorldData { size, maps, ..WorldData::default() };
        Map { version: 10, timestamp_ms: 0, world, payload }
    }

    pub fn layer(&self, name: &str) -> Option<&[u8]> {
        let layer = self.world.maps.iter().find(|m| m.name == name)?;
        self.payload.get(layer.range.clone())
    }
}

/// port: WorldSerialization.Load
pub fn parse(bytes: &[u8]) -> Result<Map> {
    let mut r = Reader::new(bytes);
    let version = r.u32_le()?;
    let timestamp_ms = match version {
        9 => 0,
        10 => r.i64_le()?,
        v => return Err(Error::UnsupportedVersion(v)),
    };
    let payload = lz4stream::decompress(&mut r)?;
    let world = world::parse_world(&payload)?;
    Ok(Map { version, timestamp_ms, world, payload })
}

/// Side of a square layer of `len` bytes with `stride` bytes per texel (planes × element size).
pub fn square_res(len: usize, stride: usize) -> Option<usize> {
    if stride == 0 || !len.is_multiple_of(stride) {
        return None;
    }
    let px = len / stride;
    let res = px.isqrt();
    (res > 0 && res * res == px).then_some(res)
}

/// Jungle appended a fifth plane; lower indices are unchanged, so pre-jungle maps carry 4.
const BIOME_PLANES: [usize; 2] = [5, 4];

/// `(planes, res)` of a biome layer of `len` bytes; see README.md.
pub fn biome_planes(len: usize) -> Option<(usize, usize)> {
    BIOME_PLANES
        .into_iter()
        .find_map(|planes| square_res(len, planes).map(|res| (planes, res)))
}

//! The shore vector map vanilla's TerrainTexturing builds at load (`rsf_unity::distance_field`, shared
//! with the server) in the shader's units: metres (vanilla stores texels and scales in the shader).
//! Only the ocean counts as water: land = terrain at or above `level` (the server's
//! `world::shore_map` takes the map's rivers and lakes too, as vanilla does).

use rsf_unity::distance_field::{closest_power_of_two, field, job_workers};

use crate::terrain::heights::Heights;

/// With no land at all every texel is this far out (vanilla's default).
const FAR: f32 = 10000.0;

pub struct ShoreMap {
    pub size: usize,
    /// Per texel (row z, column x): direction to shore (Unity x, z), signed distance (m),
    /// terrain height (Unity y).
    pub texels: Vec<[f32; 4]>,
}

impl ShoreMap {
    pub fn build(h: &Heights, level: f32) -> Self {
        let size = (closest_power_of_two(h.res) >> 1).max(4);
        let scale = h.size / size as f32;
        let half = h.size * 0.5;
        let heights: Vec<f32> = (0..size * size)
            .map(|i| {
                let (x, z) = ((i % size) as f32 + 0.5, (i / size) as f32 + 0.5);
                h.bilinear(x * scale - half, z * scale - half)
            })
            .collect();
        let land: Vec<bool> = heights.iter().map(|&y| y >= level).collect();
        let vectors = if land.contains(&true) { field(size, &land, job_workers()).1 } else { vec![[0.0, 0.0, FAR / scale, 0.0]; size * size] };
        let texels = vectors.iter().zip(heights).map(|(v, y)| [v[0], v[1], v[2] * scale, y]).collect();
        Self { size, texels }
    }
}

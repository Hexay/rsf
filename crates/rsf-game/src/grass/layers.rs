//! The `.map` layers the foliage kernel samples, read on the CPU the way the client's textures
//! are sampled: topology and biome point-sampled, splats bilinear (texel centres at
//! `(i + 0.5) / res`), heights from the rendered terrain. uv = (Unity xz + size/2) / size.

use super::rules::Cell;
use crate::terrain::heights::Heights;
use rsf_map::Map;
use std::sync::Arc;

/// `TerrainBiome.Enum`: Arid, Temperate, Tundra, Arctic, Jungle.
const JUNGLE: u32 = 16;
/// The kernel skips a cell with a hole within this many hole-map texels.
const HOLE_REACH: i32 = 2;

/// A plane-major byte layer of `planes` planes.
struct Planes {
    data: Vec<u8>,
    res: usize,
    planes: usize,
}

impl Planes {
    fn new(data: &[u8], planes: usize) -> Option<Self> {
        let px = data.len() / planes.max(1);
        let res = (px as f64).sqrt().round() as usize; // as-ok: render
        (res > 0 && res * res * planes == data.len()).then(|| Self {
            data: data.to_vec(),
            res,
            planes,
        })
    }

    fn at(&self, p: usize, x: usize, z: usize) -> f32 {
        self.data[p * self.res * self.res + z * self.res + x] as f32 / 255.0
    }

    fn texel(&self, u: f32) -> usize {
        ((u * self.res as f32) as isize).clamp(0, self.res as isize - 1) as usize // as-ok: render
    }

    fn bilinear(&self, p: usize, u: f32, v: f32) -> f32 {
        let l = self.res as f32 - 1.0;
        let fx = (u * self.res as f32 - 0.5).clamp(0.0, l);
        let fz = (v * self.res as f32 - 0.5).clamp(0.0, l);
        let (x0, z0) = (fx as usize, fz as usize); // as-ok: render
        let (x1, z1) = ((x0 + 1).min(self.res - 1), (z0 + 1).min(self.res - 1));
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let lo = self.at(p, x0, z0) + (self.at(p, x1, z0) - self.at(p, x0, z0)) * tx;
        let hi = self.at(p, x0, z1) + (self.at(p, x1, z1) - self.at(p, x0, z1)) * tx;
        lo + (hi - lo) * tz
    }
}

pub struct MapLayers {
    pub size: f32,
    pub heights: Arc<Heights>,
    splat: Option<Planes>,
    biome: Option<Planes>,
    topology: Option<(Vec<u8>, usize)>,
    /// Hole texels (alpha < 0.5), when the map has any.
    holes: Option<Planes>,
}

impl MapLayers {
    pub fn new(map: &Map, heights: Arc<Heights>) -> Self {
        let topology = map.layer("topology").and_then(|l| {
            let res = ((l.len() / 4) as f64).sqrt().round() as usize; // as-ok: render
            (res * res * 4 == l.len()).then(|| (l.to_vec(), res))
        });
        Self {
            size: map.world.size as f32,
            heights,
            splat: map.layer("splat").and_then(|l| Planes::new(l, 8)),
            biome: map.layer("biome").and_then(|l| {
                let (planes, _) = rsf_map::biome_planes(l.len())?;
                Planes::new(l, planes)
            }),
            topology,
            holes: map
                .layer("alpha")
                .filter(|l| l.iter().any(|&a| a < 128))
                .and_then(|l| Planes::new(l, 1)),
        }
    }

    fn uv(&self, x: f32, z: f32) -> (f32, f32) {
        let half = self.size * 0.5;
        ((x + half) / self.size, (z + half) / self.size)
    }

    fn topology(&self, u: f32, v: f32) -> u32 {
        let Some((data, res)) = &self.topology else {
            return 1;
        };
        let t = |c: f32| ((c * *res as f32) as isize).clamp(0, *res as isize - 1) as usize; // as-ok: render
        let i = (t(v) * res + t(u)) * 4;
        u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]])
    }

    /// The dominant biome bit; Jungle when the remainder outweighs every channel.
    fn biome(&self, u: f32, v: f32) -> u32 {
        let Some(b) = &self.biome else { return 2 };
        let (x, z) = (b.texel(u), b.texel(v));
        let w: [f32; 4] = std::array::from_fn(|p| if p < b.planes { b.at(p, x, z) } else { 0.0 });
        let max = w.iter().copied().fold(0.0, f32::max);
        if 1.0 - w.iter().sum::<f32>() >= max {
            return JUNGLE;
        }
        w.iter().position(|&c| c >= max).map_or(JUNGLE, |i| 1 << i)
    }

    fn near_hole(&self, u: f32, v: f32) -> bool {
        let Some(h) = &self.holes else { return false };
        let (x, z) = (h.texel(u) as i32, h.texel(v) as i32);
        let last = h.res as i32 - 1;
        [(0, 0), (-1, -1), (1, -1), (1, 1), (-1, 1)].iter().any(|(dx, dz)| {
            let tx = (x + dx * HOLE_REACH).clamp(0, last) as usize;
            let tz = (z + dz * HOLE_REACH).clamp(0, last) as usize;
            h.at(0, tx, tz) < 0.5
        })
    }

    /// The layers at a cell's centre; None where a hole is near or off the map.
    pub fn cell(&self, cx: i32, cz: i32) -> Option<Cell> {
        let (x, z) = (cx as f32 + 0.5, cz as f32 + 0.5);
        let (u, v) = self.uv(x, z);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) || self.near_hole(u, v) {
            return None;
        }
        let splat = match &self.splat {
            Some(s) => std::array::from_fn(|p| s.bilinear(p, u, v)),
            None => [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        };
        Some(Cell {
            topology: self.topology(u, v),
            biome: self.biome(u, v),
            splat,
            noise: super::rules::noise(x, z),
        })
    }

    /// Biome weights (Arid, Temperate, Tundra, Arctic, Jungle) bilinear at Unity (x, z).
    pub fn biome_weights(&self, x: f32, z: f32) -> [f32; 5] {
        let Some(b) = &self.biome else {
            return [0.0, 1.0, 0.0, 0.0, 0.0];
        };
        let (u, v) = self.uv(x, z);
        let mut w = [0.0; 5];
        for (p, out) in w.iter_mut().enumerate().take(b.planes.min(4)) {
            *out = b.bilinear(p, u, v);
        }
        w[4] = (1.0 - w[..4].iter().sum::<f32>()).max(0.0);
        w
    }

    /// Terrain height and Unity normal at (x, z).
    pub fn ground(&self, x: f32, z: f32) -> (f32, [f32; 3]) {
        let h = &self.heights;
        let e = h.cell().max(0.5);
        let dx = (h.bilinear(x + e, z) - h.bilinear(x - e, z)) / (2.0 * e);
        let dz = (h.bilinear(x, z + e) - h.bilinear(x, z - e)) / (2.0 * e);
        let len = (dx * dx + 1.0 + dz * dz).sqrt();
        (h.bilinear(x, z), [-dx / len, 1.0 / len, -dz / len])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilinear_uses_texel_centres() {
        // 2x2, one plane: 0 255 / 0 255.
        let p = Planes::new(&[0, 255, 0, 255], 1).unwrap_or_else(|| panic!("square"));
        assert_eq!(p.bilinear(0, 0.25, 0.5), 0.0, "first texel centre");
        assert_eq!(p.bilinear(0, 0.75, 0.5), 1.0, "second texel centre");
        assert!((p.bilinear(0, 0.5, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(p.texel(0.99), 1);
    }
}

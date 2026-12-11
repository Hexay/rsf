//! The `.map` height layers in Unity world units. Conventions (rsf-physics `terrain`, verified
//! bit-exact against vanilla there): `TerrainMeta.Position = (-size/2, -500, -size/2)`,
//! `Size = (size, 1000, size)`, a sample is an `i16` times `1/32766`, texel `(x, z)` sits at
//! `Position + (x, z) * size / (res - 1)`, rows run south to north (Unity +Z).

/// `BitUtility.Short2Float`: 1/32766, not 1/32767.
const SHORT_2_FLOAT: f32 = 3.051944e-5;
pub const POSITION_Y: f32 = -500.0;
pub const SIZE_Y: f32 = 1000.0;

pub struct Heights {
    /// Vertices per side.
    pub res: usize,
    /// World size in metres.
    pub size: f32,
    /// Unity world y per vertex, row-major `z * res + x`.
    pub y: Vec<f32>,
}

impl Heights {
    /// A layer of little-endian shorts (`"terrain"` or `"height"`); None unless square.
    pub fn from_layer(size: u32, bytes: &[u8]) -> Option<Self> {
        let n = bytes.len() / 2;
        let res = (n as f64).sqrt().round() as usize; // as-ok: render
        if res < 2 || res * res != n {
            return None;
        }
        let y = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| POSITION_Y + i16::from_le_bytes(*b) as f32 * SHORT_2_FLOAT * SIZE_Y)
            .collect();
        Some(Self {
            res,
            size: size as f32,
            y,
        })
    }

    pub fn last(&self) -> usize {
        self.res - 1
    }

    /// Metres between neighbouring vertices.
    pub fn cell(&self) -> f32 {
        self.size / self.last() as f32
    }

    /// Height at a vertex, clamped to the grid.
    pub fn at(&self, x: usize, z: usize) -> f32 {
        let l = self.last();
        self.y[z.min(l) * self.res + x.min(l)]
    }

    /// Unity world (x, z) of a vertex.
    pub fn unity_xz(&self, x: usize, z: usize) -> (f32, f32) {
        let half = self.size * 0.5;
        (x as f32 * self.cell() - half, z as f32 * self.cell() - half)
    }

    /// Height of the full-resolution terrain mesh at Unity world (x, z): the cell's two
    /// triangles, split along `(x, z)`-`(x+1, z+1)` as `mesh` builds them (and as the
    /// rsf-physics collider does).
    pub fn mesh_height(&self, ux: f32, uz: f32) -> f32 {
        let l = self.last() as f32;
        let fx = ((ux + self.size * 0.5) / self.cell()).clamp(0.0, l);
        let fz = ((uz + self.size * 0.5) / self.cell()).clamp(0.0, l);
        let (x0, z0) = (
            (fx as usize).min(self.last() - 1), // as-ok: render
            (fz as usize).min(self.last() - 1), // as-ok: render
        );
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let h00 = self.at(x0, z0);
        let h11 = self.at(x0 + 1, z0 + 1);
        if tx >= tz {
            let h10 = self.at(x0 + 1, z0);
            h00 + tx * (h10 - h00) + tz * (h11 - h10)
        } else {
            let h01 = self.at(x0, z0 + 1);
            h00 + tz * (h01 - h00) + tx * (h11 - h01)
        }
    }

    /// Bilinear height (`TerrainHeightMap.GetHeight`'s interpolation, without its f32/f64 mix).
    pub fn bilinear(&self, ux: f32, uz: f32) -> f32 {
        let l = self.last() as f32;
        let fx = ((ux + self.size * 0.5) / self.cell()).clamp(0.0, l);
        let fz = ((uz + self.size * 0.5) / self.cell()).clamp(0.0, l);
        let (x0, z0) = (rsf_unity::cast::f32_i32(fx) as usize, rsf_unity::cast::f32_i32(fz) as usize);
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let lo = self.at(x0, z0) + (self.at(x0 + 1, z0) - self.at(x0, z0)) * tx;
        let hi = self.at(x0, z0 + 1) + (self.at(x0 + 1, z0 + 1) - self.at(x0, z0 + 1)) * tx;
        lo + (hi - lo) * tz
    }

    /// Unity-space unit normal at a vertex from central differences.
    pub fn normal(&self, x: usize, z: usize) -> [f32; 3] {
        let (xl, xr) = (x.saturating_sub(1), (x + 1).min(self.last()));
        let (zl, zr) = (z.saturating_sub(1), (z + 1).min(self.last()));
        let dx = (self.at(xr, z) - self.at(xl, z)) / ((xr - xl).max(1) as f32 * self.cell());
        let dz = (self.at(x, zr) - self.at(x, zl)) / ((zr - zl).max(1) as f32 * self.cell());
        let n = [-dx, 1.0, -dz];
        let len = (n[0] * n[0] + 1.0 + n[2] * n[2]).sqrt();
        [n[0] / len, n[1] / len, n[2] / len]
    }

    /// (min, max) height over vertices `[x0, x1] x [z0, z1]`.
    pub fn range(&self, x0: usize, z0: usize, x1: usize, z1: usize) -> (f32, f32) {
        let mut r = (f32::MAX, f32::MIN);
        for z in z0..=z1.min(self.last()) {
            for x in x0..=x1.min(self.last()) {
                let h = self.at(x, z);
                r = (r.0.min(h), r.1.max(h));
            }
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(res: usize) -> Heights {
        let shorts: Vec<u8> = (0..res * res)
            .flat_map(|i| (((i % res) * 300 + (i / res) * 7) as i16).to_le_bytes())
            .collect();
        Heights::from_layer(1000, &shorts).unwrap_or_else(|| panic!("square"))
    }

    #[test]
    fn decode_matches_unity_conventions() {
        let h = ramp(65);
        assert_eq!(h.res, 65);
        assert_eq!(h.at(0, 0), POSITION_Y);
        assert!((h.at(1, 0) - (POSITION_Y + 300.0 * SHORT_2_FLOAT * SIZE_Y)).abs() < 1e-4);
        assert_eq!(h.unity_xz(0, 64), (-500.0, 500.0));
    }

    #[test]
    fn mesh_height_hits_vertices_and_is_planar_on_a_ramp() {
        let h = ramp(65);
        let (x, z) = h.unity_xz(10, 20);
        assert!((h.mesh_height(x, z) - h.at(10, 20)).abs() < 1e-3);
        // A plane is reproduced exactly by either triangle and by bilinear.
        let (px, pz) = (x + h.cell() * 0.3, z + h.cell() * 0.7);
        assert!((h.mesh_height(px, pz) - h.bilinear(px, pz)).abs() < 1e-3);
    }

    #[test]
    fn rejects_non_square_layers() {
        assert!(Heights::from_layer(1000, &[0u8; 6]).is_none());
    }
}

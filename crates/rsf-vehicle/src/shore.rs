//! `TerrainTexturing`'s coarse shore maps (truth `shore.<size>.<seed>.bin`, tools/truth
//! `ShoreDump.cs` documents the layout): mainland and deep sea, bilinear over the texels.

use std::path::Path;

use rsf_unity::cast::MonoClamp;

use crate::player_boat::drag::V3;

/// `TerrainTexturing.ShoreData`.
#[derive(Debug, Clone, Default)]
pub struct ShoreData {
    pub size: usize,
    pub distance_scale: f32,
    pub position: V3,
    pub one_over_size: V3,
    pub distances: Vec<f32>,
    /// xy = direction to shore (Unity x, z), z = distance in texels, w = deep-sea flag.
    pub vectors: Vec<[f32; 4]>,
}

/// Both maps plus `DeepSeaManager.DeepSeaBounds` (centre, extents).
#[derive(Debug, Clone, Default)]
pub struct Shore {
    pub world_size: i32,
    pub seed: u32,
    pub deep_center: V3,
    pub deep_extents: V3,
    pub mainland: ShoreData,
    pub deep: ShoreData,
}

/// The texel corners and fractions `GetCoarse…ToShore(uv)` blend.
struct Taps {
    i00: usize,
    i10: usize,
    i01: usize,
    i11: usize,
    fx: f32,
    fz: f32,
}

impl ShoreData {
    fn uv(&self, pos: V3) -> (f32, f32) {
        ((pos[0] - self.position[0]) * self.one_over_size[0], (pos[2] - self.position[2]) * self.one_over_size[2])
    }

    fn taps(&self, (u, v): (f32, f32)) -> Taps {
        let n = self.size as i32;
        let last = n - 1;
        let (x, z) = (u * last as f32, v * last as f32);
        let (ix, iz) = (rsf_unity::cast::f32_i32(x), rsf_unity::cast::f32_i32(z));
        let (fx, fz) = (x - ix as f32, z - iz as f32);
        let (ix, iz) = (ix.mono_clamp(0, last), iz.mono_clamp(0, last));
        let dx = i32::from(x < last as f32);
        let dz = if z < last as f32 { n } else { 0 };
        let i00 = iz * n + ix;
        let i01 = i00 + dz;
        Taps { i00: i00 as usize, i10: (i00 + dx) as usize, i01: i01 as usize, i11: (i01 + dx) as usize, fx, fz }
    }

    /// port: TerrainTexturing.ShoreData.GetRawShoreVector(Vector2) — the texel at `u`, `v`, unfiltered.
    pub fn raw_vector(&self, u: f32, v: f32) -> [f32; 4] {
        self.vectors[self.taps((u, v)).i00]
    }

    /// port: TerrainTexturing.ShoreData.GetCoarseDistanceToShore(Vector3)
    pub fn coarse_distance(&self, pos: V3) -> f32 {
        let t = self.taps(self.uv(pos));
        let d = &self.distances;
        let a = (d[t.i10] - d[t.i00]) * t.fx + d[t.i00];
        let b = (d[t.i11] - d[t.i01]) * t.fx + d[t.i01];
        ((b - a) * t.fz + a) * self.distance_scale
    }

    /// port: TerrainTexturing.ShoreData.GetCoarseVectorToShore(Vector3) — (direction with y 0, distance).
    pub fn coarse_vector(&self, pos: V3) -> (V3, f32) {
        let t = self.taps(self.uv(pos));
        let v = &self.vectors;
        let lerp = |k: usize, lo: usize, hi: usize| (v[hi][k] - v[lo][k]) * t.fx + v[lo][k];
        let row0 = [lerp(0, t.i00, t.i10), lerp(1, t.i00, t.i10), lerp(2, t.i00, t.i10)];
        let row1 = [lerp(0, t.i01, t.i11), lerp(1, t.i01, t.i11), lerp(2, t.i01, t.i11)];
        let mix = |k: usize| (row1[k] - row0[k]) * t.fz + row0[k];
        ([mix(0), 0.0, mix(1)], mix(2) * self.distance_scale)
    }
}

impl Shore {
    /// `DeepSeaManager.IsInsideDeepSea` (`Bounds.Contains`, inclusive).
    pub fn in_deep_sea(&self, p: V3) -> bool {
        (0..3).all(|k| self.deep_center[k] - self.deep_extents[k] <= p[k] && p[k] <= self.deep_center[k] + self.deep_extents[k])
    }

    /// port: TerrainTexturing.GetMap(Vector3)
    pub fn map(&self, p: V3) -> &ShoreData {
        if self.in_deep_sea(p) { &self.deep } else { &self.mainland }
    }

    /// port: TerrainTexturing.GetCoarseDistanceToShore (also the indirect job's per point).
    pub fn coarse_distance(&self, p: V3) -> f32 {
        self.map(p).coarse_distance(p)
    }

    /// port: TerrainTexturing.GetCoarseVectorToShore
    pub fn coarse_vector(&self, p: V3) -> (V3, f32) {
        rsf_vectors::cover::hit("TerrainTexturing.GetCoarseVectorToShore");
        self.map(p).coarse_vector(p)
    }

    /// `<truth>/shore.<size>.<seed>.bin`.
    pub fn load_world(truth: &Path, size: u32, seed: u32) -> Result<Self, String> {
        Self::load(&truth.join(format!("shore.{size}.{seed}.bin")))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(b: &[u8]) -> Result<Self, String> {
        let mut r = Reader { b, at: 0 };
        if r.take(8)? != b"RSFSHOR1" {
            return Err("not a shore map (magic)".into());
        }
        let world_size = r.i32()?;
        let seed = r.i32()? as u32;
        let deep_center = r.v3()?;
        let deep_extents = r.v3()?;
        let mainland = r.map()?;
        let deep = r.map()?;
        Ok(Self { world_size, seed, deep_center, deep_extents, mainland, deep })
    }
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.at..self.at + n).ok_or("truncated")?;
        self.at += n;
        Ok(s)
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().map_err(|_| "i32")?))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().map_err(|_| "f32")?))
    }

    fn v3(&mut self) -> Result<V3, String> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }

    fn map(&mut self) -> Result<ShoreData, String> {
        let size = usize::try_from(self.i32()?).map_err(|_| "negative map size")?;
        let distance_scale = self.f32()?;
        let position = self.v3()?;
        let _size_m = self.v3()?;
        let one_over_size = self.v3()?;
        let _default_distance = self.f32()?;
        let _default_vector = [self.f32()?, self.f32()?, self.f32()?, self.f32()?];
        let n = size * size;
        let distances = (0..n).map(|_| self.f32()).collect::<Result<_, _>>()?;
        let vectors = (0..n).map(|_| Ok([self.f32()?, self.f32()?, self.f32()?, self.f32()?])).collect::<Result<_, String>>()?;
        Ok(ShoreData { size, distance_scale, position, one_over_size, distances, vectors })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(size: usize, d: impl Fn(usize, usize) -> f32) -> ShoreData {
        let distances: Vec<f32> = (0..size * size).map(|i| d(i % size, i / size)).collect();
        let vectors = distances.iter().map(|&x| [1.0, 0.0, x, 0.0]).collect();
        ShoreData { size, distance_scale: 2.0, position: [0.0; 3], one_over_size: [0.25, 0.25, 0.25], distances, vectors }
    }

    #[test]
    fn bilinear_and_edges() {
        let m = flat(5, |x, z| (x + 10 * z) as f32);
        // uv (0.5, 0.5) → texel (2, 2) exactly
        assert_eq!(m.coarse_distance([2.0, 0.0, 2.0]), 22.0 * 2.0);
        // halfway between x 2 and 3
        assert_eq!(m.coarse_distance([2.5, 0.0, 2.0]), 22.5 * 2.0);
        // the far edge takes no +1 tap
        assert_eq!(m.coarse_distance([4.0, 0.0, 4.0]), 44.0 * 2.0);
        let (dir, dist) = m.coarse_vector([2.5, 0.0, 2.0]);
        assert_eq!((dir, dist), ([1.0, 0.0, 0.0], 22.5 * 2.0));
    }
}

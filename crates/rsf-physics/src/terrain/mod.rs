//! The terrain: `TerrainMeta.HeightMap` queries (bilinear height, interpolated normal) and the
//! `TerrainCollider` heightfield physics queries hit.
//!
//! They are two different height arrays. A cached server applies the `.map` "terrain" layer to the
//! TerrainCollider (GenerateTerrainMesh.cs:11, `RunOnCache`) and afterwards reloads the HeightMap
//! from the "height" layer (GenerateTextures.cs:18) — see docs/physics/PHYSICS.md.
//!
//! Height/normal provenance: rust-seed-reversal `worldgen/src/terrain/sample/{coords,height}.rs`
//! (the `wide_normals` Mono spelling, scored against the game there).

pub mod deep_sea;
mod heightfield;
pub mod normal_texture;

use std::sync::{Arc, PoisonError, RwLock};

use rsf_cast::MonoClamp;

pub use heightfield::{Heightfield, PxSweep};

use crate::math::slerp::slerp;
use crate::math::unity::normalized_managed as mono_normalized;
use crate::math::{Vec3, v3};

/// `TerrainMeta.Position.y` and `Size.y`: a 1000 m box centred on y=0 at every world size.
pub const POSITION_Y: f32 = -500.0;
pub const SIZE_Y: f32 = 1000.0;
/// `BitUtility.Short2Float` — not `1/32767`; the game hard-codes this constant.
pub const SHORT_2_FLOAT: f32 = 3.051944e-5;

#[derive(Debug)]
pub struct Terrain {
    size: f32,
    res: i32,
    position: Vec3,
    meta: Vec<i16>,
    collider: Heightfield,
    /// `deepSeaHeights` (`res`²); the server's deep sea terrain swaps it as islands blit.
    deep_sea: RwLock<Arc<Vec<i16>>>,
}

impl Terrain {
    /// `meta` is the "height" layer, `collider` the "terrain" layer; both `res * res` shorts.
    pub fn new(size: u32, meta: Vec<i16>, collider: &[i16]) -> Option<Terrain> {
        let res = (meta.len() as f64).sqrt() as usize; // as-ok: a data size
        if res < 2 || res * res != meta.len() || collider.len() != meta.len() {
            return None;
        }
        let half = -(size as f32) * 0.5;
        let position = v3(half, POSITION_Y, half);
        let collider = Heightfield::new(res, size as f32, position, collider);
        Some(Terrain {
            size: size as f32,
            res: res as i32,
            position,
            meta,
            collider,
            deep_sea: RwLock::new(deep_sea::floor_layer(res)),
        })
    }

    /// Replaces `deepSeaHeights` (ignored unless `res`²).
    pub fn set_deep_sea(&self, data: Arc<Vec<i16>>) {
        if data.len() == self.meta.len() {
            *self.deep_sea.write().unwrap_or_else(PoisonError::into_inner) = data;
        }
    }

    fn deep_sea_layer(&self) -> Arc<Vec<i16>> {
        self.deep_sea.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn from_map(map: &rsf_map::Map) -> Result<Terrain, String> {
        let shorts = |name: &str| -> Result<Vec<i16>, String> {
            let bytes = map
                .layer(name)
                .ok_or_else(|| format!("map has no {name:?} layer"))?;
            Ok(bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect())
        };
        let meta = shorts("height")?;
        let collider = shorts("terrain").unwrap_or_else(|_| meta.clone());
        Terrain::new(map.world.size, meta, &collider)
            .ok_or_else(|| "height layers are not one square size".into())
    }

    pub fn size(&self) -> f32 {
        self.size
    }

    pub fn res(&self) -> i32 {
        self.res
    }

    pub fn heightfield(&self) -> &Heightfield {
        &self.collider
    }

    /// `TerrainMeta.NormalizeX`: one wide expression, narrowed once.
    pub fn normalize_x(&self, x: f32) -> f32 {
        ((x as f64 - self.position.x as f64) * (1.0f32 / self.size) as f64) as f32
    }

    pub fn normalize_z(&self, z: f32) -> f32 {
        ((z as f64 - self.position.z as f64) * (1.0f32 / self.size) as f64) as f32
    }

    /// port: TerrainHeightMap.GetHeight(Vector3) (TerrainHeightMap.cs:405).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let h01 = match deep_sea::normalize(x, z) {
            Some((u, v)) => self.height01(&self.deep_sea_layer(), u, v),
            None => self.height01(&self.meta, self.normalize_x(x), self.normalize_z(z)),
        };
        (self.position.y as f64 + h01 as f64 * SIZE_Y as f64) as f32
    }

    /// port: TerrainMeta.SampleTerrainMeshHeight — the TerrainCollider's ("terrain" layer)
    /// interpolated height, not the HeightMap's.
    pub fn mesh_height(&self, x: f32, z: f32) -> f32 {
        self.collider
            .interpolated_height(self.normalize_x(x), self.normalize_z(z))
    }

    /// port: TerrainHeightMap.GetHeight(int, int) — one heightmap texel, no interpolation.
    pub fn texel_height(&self, x: i32, z: i32) -> f32 {
        (self.position.y as f64 + h01_at(&self.meta, z * self.res + x) as f64 * SIZE_Y as f64) as f32
    }

    /// `TerrainMeta.Center.x` (and `.z`): `Position + Size * 0.5`.
    pub fn center_xz(&self) -> f32 {
        self.position.x + self.size * 0.5
    }

    /// `TerrainMeta.OutOfBounds` (x/z outside the terrain square).
    pub fn out_of_bounds(&self, x: f32, z: f32) -> bool {
        x < self.position.x
            || z < self.position.z
            || x > self.position.x + self.size
            || z > self.position.z + self.size
    }

    /// port: TerrainHeightMap.GetNormal(Vector3) (TerrainHeightMap.cs:570) → HeightMapData.GetNormal.
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        match deep_sea::normalize(x, z) {
            Some((u, v)) => self.normal01_in(&self.deep_sea_layer(), u, v),
            None => self.normal01(self.normalize_x(x), self.normalize_z(z)),
        }
    }

    /// port: TerrainHeightMap.GetNormal(float, float) → HeightMapData.GetNormal(Vector2, ...).
    pub fn normal01(&self, norm_x: f32, norm_z: f32) -> Vec3 {
        self.normal01_in(&self.meta, norm_x, norm_z)
    }

    /// port: TerrainHeightMap.GetNormal(int, int): one texel's.
    pub fn normal_at(&self, x: i32, z: i32) -> Vec3 {
        self.cell_normal(&self.meta, x, z)
    }

    fn normal01_in(&self, data: &[i16], norm_x: f32, norm_z: f32) -> Vec3 {
        let last = self.res - 1;
        // Every step is f32 here: `float num2 = uv.x * (float)num;` stores to a float local.
        let fx = norm_x * last as f32;
        let fz = norm_z * last as f32;
        let x0 = rsf_cast::f32_i32(fx).mono_clamp(0, last);
        let z0 = rsf_cast::f32_i32(fz).mono_clamp(0, last);
        let x1 = (x0 + 1).min(last);
        let z1 = (z0 + 1).min(last);
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;
        let cell = |x, z| self.cell_normal(data, x, z);
        let lower = slerp(cell(x0, z0), cell(x1, z0), tx);
        let upper = slerp(cell(x0, z1), cell(x1, z1), tx);
        mono_normalized(slerp(lower, upper, tz))
    }

    /// `HeightMapData.GetHeight01`: the lower row's blend is the only float local, so it is the
    /// only intermediate that narrows.
    fn height01(&self, data: &[i16], norm_x: f32, norm_z: f32) -> f32 {
        let (res, last) = (self.res, self.res - 1);
        let fx = norm_x as f64 * last as f64;
        let fz = norm_z as f64 * last as f64;
        let (ix, iz) = (rsf_cast::f64_i32(fx), rsf_cast::f64_i32(fz));
        let tx = ((fx - f64::from(ix)) as f32).mono_clamp(0.0, 1.0) as f64;
        let tz = ((fz - f64::from(iz)) as f32).mono_clamp(0.0, 1.0) as f64;
        let x = ix.mono_clamp(0, last);
        let z = iz.mono_clamp(0, last);
        let step_x = if fx < last as f64 { 1 } else { 0 };
        let step_z = if fz < last as f64 { res } else { 0 };
        let base = z * res + x;
        let at = |i: i32| h01_at(data, i) as f64;
        let (h00, h10, h01, h11) = (
            at(base),
            at(base + step_x),
            at(base + step_z),
            at(base + step_z + step_x),
        );
        let lower = ((h10 - h00) * tx + h00) as f32 as f64;
        (((h11 - h01) * tx + h01 - lower) * tz + lower) as f32
    }

    /// One-sided gradient from the `(x-1, z-1)` corner, Mono-wide.
    fn cell_normal(&self, data: &[i16], x: i32, z: i32) -> Vec3 {
        let last = self.res - 1;
        let (xl, zl) = ((x - 1).mono_clamp(0, last), (z - 1).mono_clamp(0, last));
        let (xr, zr) = ((x + 1).mono_clamp(0, last), (z + 1).mono_clamp(0, last));
        let at = |x: i32, z: i32| h01_at(data, z * self.res + x);
        let origin = at(xl, zl) as f64;
        let dx = (at(xr, zl) as f64 - origin) * 0.5;
        let dz = (at(xl, zr) as f64 - origin) * 0.5;
        let norm_y = self.size / SIZE_Y / self.res as f32;
        mono_normalized(v3((-dx) as f32, norm_y, (-dz) as f32))
    }

    pub fn memory_bytes(&self) -> usize {
        (self.meta.capacity() + self.deep_sea_layer().len()) * 2 + self.collider.memory_bytes()
    }
}

fn h01_at(data: &[i16], index: i32) -> f32 {
    data[index as usize] as f32 * SHORT_2_FLOAT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(res: usize, value: i16) -> Terrain {
        let data = vec![value; res * res];
        Terrain::new(1000, data.clone(), &data).unwrap_or_else(|| panic!("terrain"))
    }

    #[test]
    fn flat_terrain_has_constant_height_and_up_normal() {
        let t = flat(65, 16383);
        let expected = (POSITION_Y as f64 + (16383.0f32 * SHORT_2_FLOAT) as f64 * 1000.0) as f32;
        assert_eq!(t.height(12.3, -400.0), expected);
        assert_eq!(t.normal(12.3, -400.0), v3(-0.0, 1.0, -0.0));
    }

    #[test]
    fn a_ramp_interpolates_linearly_in_x() {
        let res = 65usize;
        let data: Vec<i16> = (0..res * res).map(|i| ((i % res) * 100) as i16).collect();
        let t = Terrain::new(1000, data.clone(), &data).unwrap_or_else(|| panic!("terrain"));
        let cell = 1000.0 / 64.0;
        let a = t.height(-500.0 + cell * 10.0, 0.0);
        let b = t.height(-500.0 + cell * 10.5, 0.0);
        let c = t.height(-500.0 + cell * 11.0, 0.0);
        assert!(((b - a) - (c - b)).abs() < 1e-3, "{a} {b} {c}");
        assert!(
            t.normal(0.0, 0.0).x < 0.0,
            "a slope rising in +x leans its normal to -x"
        );
    }
}

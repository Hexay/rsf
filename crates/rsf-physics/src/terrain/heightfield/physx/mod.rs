//! The TerrainCollider as the `PxHeightField` Unity builds (research/physx-spike.md § Facts):
//! rows along x, columns along z, every sample's tess bit set, heightScale `SIZE_Y / 32766`,
//! samples = the `.map` "terrain" shorts, an unrotated pose at the terrain position. Queries here
//! transcribe PhysX 4.1.2 (GuHeightFieldUtil.h, GuSweepsHF.cpp, NpSceneQueries.cpp): see
//! docs/physics/PHYSICS.md § Sphere sweeps.

mod sweep;
mod trace;

pub use sweep::PxSweep;

use crate::math::{Vec3, v3};

/// `HeightFieldUtil` over one `Gu::HeightField` with its `PxHeightFieldGeometry` and pose.
#[derive(Debug)]
pub(crate) struct PxField {
    /// Rows = columns.
    res: usize,
    /// `PxHeightFieldSample::height` in PhysX order, `row * res + column` (= `x * res + z`).
    samples: Vec<i16>,
    min_height: i16,
    max_height: i16,
    row_scale: f32,
    column_scale: f32,
    height_scale: f32,
    one_over_row: f32,
    one_over_column: f32,
    one_over_height: f32,
    pose: Vec3,
}

/// `selectMax` / `selectMin` (`PxMax` / `PxMin` on floats): `a > b ? a : b`.
pub(super) fn px_max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

pub(super) fn px_min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

fn px_sign(a: f32) -> f32 {
    if a >= 0.0 { 1.0 } else { -1.0 }
}

/// `Gu::intersectRayAABB2` (scalar, with `RAYAABB_EPSILON`): `(tnear < tfar, tnear, tfar)`.
pub(super) fn ray_aabb2(min: Vec3, max: Vec3, ro: Vec3, rd: Vec3, max_dist: f32) -> (bool, f32, f32) {
    const EPS: f32 = 0.00001;
    let slab = |lo: f32, hi: f32, o: f32, d: f32| {
        let inv = 1.0 / (px_max(d.abs(), 1e-9) * px_sign(d));
        let (t0, t1) = ((lo - EPS - o) * inv, (hi + EPS - o) * inv);
        (px_min(t0, t1), px_max(t0, t1))
    };
    let (x0, x1) = slab(min.x, max.x, ro.x, rd.x);
    let (y0, y1) = slab(min.y, max.y, ro.y, rd.y);
    let (z0, z1) = slab(min.z, max.z, ro.z, rd.z);
    let tnear = px_max(px_max(px_max(x0, y0), z0), 0.0);
    let tfar = px_min(px_min(px_min(x1, y1), z1), max_dist);
    (tnear < tfar, tnear, tfar)
}

/// `PxBounds3::getCenter` / `getExtents`.
pub(super) fn center_extents(min: Vec3, max: Vec3) -> (Vec3, Vec3) {
    ((min + max) * 0.5, (max - min) * 0.5)
}

impl PxField {
    /// `raw` is row-major `z * res + x` as the `.map` stores it; `origin` the terrain position.
    pub(crate) fn new(res: usize, size: f32, origin: Vec3, size_y: f32, raw: &[i16]) -> PxField {
        let mut samples = vec![0i16; res * res];
        for z in 0..res {
            for x in 0..res {
                samples[x * res + z] = raw[z * res + x];
            }
        }
        let cell = size / (res - 1) as f32;
        let height_scale = size_y / 32766.0;
        PxField {
            res,
            min_height: samples.iter().copied().min().unwrap_or(0),
            max_height: samples.iter().copied().max().unwrap_or(0),
            samples,
            row_scale: cell,
            column_scale: cell,
            height_scale,
            one_over_row: 1.0 / cell,
            one_over_column: 1.0 / cell,
            one_over_height: 1.0 / height_scale,
            pose: origin,
        }
    }

    pub(crate) fn memory_bytes(&self) -> usize {
        self.samples.capacity() * 2
    }

    /// `HeightField::getHeight(vertexIndex)`, unscaled.
    fn height(&self, vertex: usize) -> f32 {
        self.samples[vertex] as f32
    }

    /// `getVertex` → `hf2worldp` under an unrotated pose at `p` (the identity rotation is exact).
    fn vertex(&self, row: usize, column: usize, p: Vec3) -> Vec3 {
        v3(
            row as f32 * self.row_scale + p.x,
            self.height(row * self.res + column) * self.height_scale + p.y,
            column as f32 * self.column_scale + p.z,
        )
    }

    /// `HeightFieldUtil::getTriangle` in world space; tess bit set (`isZerothVertexShared`).
    fn triangle(&self, index: u32, p: Vec3) -> [Vec3; 3] {
        let cell = (index >> 1) as usize;
        let (r, c) = (cell / self.res, cell % self.res);
        let v = |dr: usize, dc: usize| self.vertex(r + dr, c + dc, p);
        if index & 1 == 0 {
            [v(1, 0), v(0, 0), v(1, 1)]
        } else {
            [v(0, 1), v(1, 1), v(0, 0)]
        }
    }

    /// `HeightFieldUtil::computeLocalBounds`.
    fn local_bounds(&self) -> (Vec3, Vec3) {
        let last = (self.res - 1) as f32;
        let mut min = v3(0.0, self.min_height as f32 * self.height_scale, 0.0);
        let mut max = v3(last * self.row_scale, self.max_height as f32 * self.height_scale, last * self.column_scale);
        let delta_y = 1e-3 * 0.5 - (max.y - min.y);
        if delta_y > 0.0 {
            max.y += delta_y * 0.6;
            min.y -= delta_y * 0.6;
        }
        (min, max)
    }

    /// `Gu::computeBounds` for the shape at `pose` (`transformNoEmptyTestV`, no inflation):
    /// `(min, max)` in world space.
    fn world_bounds(&self) -> (Vec3, Vec3) {
        let last = (self.res - 1) as f32;
        let (lo, hi) = (self.min_height as f32, self.max_height as f32);
        let (c, e) = center_extents(v3(0.0, lo, 0.0), v3(last, hi, last));
        let p = self.pose;
        let center = v3(self.row_scale * c.x + p.x, self.height_scale * c.y + p.y, self.column_scale * c.z + p.z);
        let ext = v3(self.row_scale * e.x, self.height_scale * e.y, self.column_scale * e.z);
        (center - ext, center + ext)
    }
}

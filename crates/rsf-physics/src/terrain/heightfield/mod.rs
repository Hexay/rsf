//! The `TerrainCollider` heightfield. Rays and sphere sweeps are PhysX's own (`physx`,
//! bit-exact); overlaps model it: two up-facing triangles per cell (docs/physics/PHYSICS.md).

mod box_sweep;
mod physx;

pub use physx::{PxRay, PxSweep};

use super::{SHORT_2_FLOAT, SIZE_Y};
use crate::math::{Aabb, Vec3, v3};
use crate::shape::{ShapeHit, Volume};

#[derive(Debug)]
pub struct Heightfield {
    px: physx::PxField,
    /// Vertices per side.
    res: usize,
    cell: f32,
    origin: Vec3,
    /// World y per vertex, row-major `z * res + x`.
    heights: Vec<f32>,
}

impl Heightfield {
    pub(super) fn new(res: usize, size: f32, origin: Vec3, raw: &[i16]) -> Heightfield {
        let heights: Vec<f32> = raw
            .iter()
            .map(|&s| origin.y + (s as f32 * SHORT_2_FLOAT) * SIZE_Y)
            .collect();
        let cells = res - 1;
        Heightfield {
            px: physx::PxField::new(res, size, origin, SIZE_Y, raw),
            res,
            cell: size / cells as f32,
            origin,
            heights,
        }
    }

    pub fn memory_bytes(&self) -> usize {
        self.px.memory_bytes() + self.heights.capacity() * 4
    }

    /// `TerrainData.GetInterpolatedHeight` over the collider heights, world y; `norm_x`/`norm_z`
    /// are `TerrainMeta.NormalizeX/Z`. Bilinear per cell (Unity's terrain sample, not the
    /// triangle surface).
    pub fn interpolated_height(&self, norm_x: f32, norm_z: f32) -> f32 {
        let last = (self.res - 1) as f32;
        let fx = (norm_x.clamp(0.0, 1.0) * last).min(last);
        let fz = (norm_z.clamp(0.0, 1.0) * last).min(last);
        let (x0, z0) = (fx.floor() as usize, fz.floor() as usize); // as-ok: clamped above
        let (x1, z1) = ((x0 + 1).min(self.res - 1), (z0 + 1).min(self.res - 1));
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let h = |x: usize, z: usize| self.heights[z * self.res + x];
        let lower = h(x0, z0) + (h(x1, z0) - h(x0, z0)) * tx;
        let upper = h(x0, z1) + (h(x1, z1) - h(x0, z1)) * tx;
        lower + (upper - lower) * tz
    }

    fn vertex(&self, x: usize, z: usize) -> Vec3 {
        v3(
            self.origin.x + x as f32 * self.cell,
            self.heights[z * self.res + x],
            self.origin.z + z as f32 * self.cell,
        )
    }

    /// Cell `(x, z)`'s triangles, wound up-facing, diagonal `(x,z)`–`(x+1,z+1)`.
    fn triangles(&self, x: usize, z: usize) -> [[Vec3; 3]; 2] {
        let (v00, v10, v01, v11) = (
            self.vertex(x, z),
            self.vertex(x + 1, z),
            self.vertex(x, z + 1),
            self.vertex(x + 1, z + 1),
        );
        [[v00, v01, v11], [v00, v11, v10]]
    }

    fn cell_range(&self, x: usize, z: usize) -> (f32, f32) {
        let hs = [
            self.heights[z * self.res + x],
            self.heights[z * self.res + x + 1],
            self.heights[(z + 1) * self.res + x],
            self.heights[(z + 1) * self.res + x + 1],
        ];
        (
            hs.iter().copied().fold(f32::INFINITY, f32::min),
            hs.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        )
    }

    /// `PxScene::sweep` of a sphere against the terrain alone, initial overlaps included
    /// (`distance` 0); `triangle` is PhysX's face index.
    pub fn sweep_sphere_physx(&self, origin: Vec3, radius: f32, dir: Vec3, max: f32) -> Option<PxSweep> {
        self.px.sweep_sphere(origin, radius, dir, max)
    }

    /// What `sweep_sphere_physx` hands the narrowphase: the heightfield pose and the sweep distance
    /// after the scene layer's clip (`None`: clipped away).
    pub fn sweep_sphere_inputs(&self, origin: Vec3, radius: f32, dir: Vec3, max: f32) -> Option<(Vec3, f32)> {
        self.px.sweep_inputs(origin, radius, dir, max)
    }

    /// `sweepCapsule_HeightFieldGeom` alone, the heightfield posed at `pose` (`terrain-sweep-check`).
    pub fn sweep_sphere_narrow(&self, pose: Vec3, origin: Vec3, radius: f32, dir: Vec3, distance: f32) -> Option<PxSweep> {
        self.px.sweep_capsule(pose, origin, radius, dir, distance)
    }

    /// `PxScene::raycast` against the terrain alone; `dir` as `new Ray` normalised it.
    pub fn raycast_physx(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<PxRay> {
        self.px.raycast(origin, dir, max)
    }

    /// The terrain position (`terrain-ray-check`).
    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// The field as tools/unity-native's `physx_oracle` loads it: `(.samples, .terrain)`.
    pub fn native_files(&self) -> (Vec<u8>, String) {
        self.px.native_files()
    }

    /// Nearest hit of a ray (`radius` 0) or sphere sweep along unit `dir`, front faces only; a
    /// sphere touching at the start does not hit.
    pub(crate) fn cast(&self, radius: f32, origin: Vec3, dir: Vec3, max: f32) -> Option<ShapeHit> {
        if radius > 0.0 {
            return self
                .px
                .sweep_sphere(origin, radius, dir, max)
                .filter(|h| h.distance != 0.0)
                .map(|h| ShapeHit { t: h.distance, point: h.point, normal: h.normal, feature: h.triangle });
        }
        self.px
            .raycast(origin, dir, max)
            .map(|h| ShapeHit { t: h.distance, point: h.point, normal: h.normal, feature: h.triangle })
    }

    /// Whether `volume` touches the surface. A volume wholly under the ground does not: PhysX 4
    /// heightfields have no thickness (vanilla's `CheckInsideAnyCollider` adds a height test for this).
    pub(crate) fn overlaps(&self, volume: &Volume) -> bool {
        self.any_cell(&volume.aabb(), |x, z| self.triangles(x, z).iter().any(|tri| volume.separation(tri) <= 0.0))
    }

    /// Whether `test` holds for a cell under `b` whose height range meets it.
    fn any_cell(&self, b: &Aabb, mut test: impl FnMut(usize, usize) -> bool) -> bool {
        let cells = self.res - 1;
        let to_cell = |v: f32, o: f32| ((v - o) / self.cell).floor();
        let (x0, x1) = (
            to_cell(b.min.x, self.origin.x),
            to_cell(b.max.x, self.origin.x),
        );
        let (z0, z1) = (
            to_cell(b.min.z, self.origin.z),
            to_cell(b.max.z, self.origin.z),
        );
        if x1 < 0.0 || z1 < 0.0 || x0 >= cells as f32 || z0 >= cells as f32 {
            return false;
        }
        let clamp = |v: f32| (v.max(0.0) as usize).min(cells - 1); // as-ok: our query, guarded above
        for z in clamp(z0)..=clamp(z1) {
            for x in clamp(x0)..=clamp(x1) {
                let (lo, hi) = self.cell_range(x, z);
                if b.max.y < lo || b.min.y > hi {
                    continue;
                }
                if test(x, z) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;

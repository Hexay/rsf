//! The `TerrainCollider` heightfield. Sphere sweeps are PhysX's own (`physx`, bit-exact); rays
//! and overlaps model it: two up-facing triangles per cell, found through a min/max pyramid of
//! 8×8-cell tiles (docs/physics/PHYSICS.md, open questions).

mod physx;

pub use physx::PxSweep;

use super::{SHORT_2_FLOAT, SIZE_Y};
use crate::math::{Aabb, Vec3, inverse_dir, v3};
use crate::mesh::intersect_ray_triangle;
use crate::shape::{ShapeHit, Volume};

const TILE: usize = 8;

#[derive(Debug)]
pub struct Heightfield {
    px: physx::PxField,
    /// Vertices per side.
    res: usize,
    cell: f32,
    origin: Vec3,
    /// World y per vertex, row-major `z * res + x`.
    heights: Vec<f32>,
    /// `levels[0]` is per tile; each level above halves the side. `(min_y, max_y)`.
    levels: Vec<(usize, Vec<(f32, f32)>)>,
}

/// The pyramid level above `below`: half the side, each entry the min/max of a 2×2 block.
fn coarser(side: usize, below: &[(f32, f32)]) -> (usize, Vec<(f32, f32)>) {
    let up = side.div_ceil(2);
    let mut level = vec![(f32::INFINITY, f32::NEG_INFINITY); up * up];
    for z in 0..side {
        for x in 0..side {
            let (lo, hi) = below[z * side + x];
            let slot = &mut level[(z / 2) * up + x / 2];
            *slot = (slot.0.min(lo), slot.1.max(hi));
        }
    }
    (up, level)
}

impl Heightfield {
    pub(super) fn new(res: usize, size: f32, origin: Vec3, raw: &[i16]) -> Heightfield {
        let heights: Vec<f32> = raw
            .iter()
            .map(|&s| origin.y + (s as f32 * SHORT_2_FLOAT) * SIZE_Y)
            .collect();
        let cells = res - 1;
        let side = cells.div_ceil(TILE);
        let mut base = vec![(f32::INFINITY, f32::NEG_INFINITY); side * side];
        for tz in 0..side {
            for tx in 0..side {
                let mut mm = (f32::INFINITY, f32::NEG_INFINITY);
                for z in tz * TILE..=((tz + 1) * TILE).min(cells) {
                    for x in tx * TILE..=((tx + 1) * TILE).min(cells) {
                        let h = heights[z * res + x];
                        mm = (mm.0.min(h), mm.1.max(h));
                    }
                }
                base[tz * side + tx] = mm;
            }
        }
        let mut levels = vec![(side, base)];
        while let Some(next) = levels
            .last()
            .filter(|(s, _)| *s > 1)
            .map(|(s, below)| coarser(*s, below))
        {
            levels.push(next);
        }
        Heightfield {
            px: physx::PxField::new(res, size, origin, SIZE_Y, raw),
            res,
            cell: size / cells as f32,
            origin,
            heights,
            levels,
        }
    }

    pub fn memory_bytes(&self) -> usize {
        self.px.memory_bytes()
            + self.heights.capacity() * 4
            + self
                .levels
                .iter()
                .map(|(_, l)| l.capacity() * 8)
                .sum::<usize>()
    }

    /// `TerrainData.GetInterpolatedHeight` over the collider heights, world y; `norm_x`/`norm_z`
    /// are `TerrainMeta.NormalizeX/Z`. Bilinear per cell (Unity's terrain sample, not the
    /// triangle surface).
    pub fn interpolated_height(&self, norm_x: f32, norm_z: f32) -> f32 {
        let last = (self.res - 1) as f32;
        let fx = (norm_x.clamp(0.0, 1.0) * last).min(last);
        let fz = (norm_z.clamp(0.0, 1.0) * last).min(last);
        let (x0, z0) = (fx.floor() as usize, fz.floor() as usize);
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

    /// The box of `count` cells from `(x0, z0)` with the given height range.
    fn cell_box(&self, x0: usize, z0: usize, count: usize, (lo, hi): (f32, f32)) -> Aabb {
        let cells = self.res - 1;
        let (x1, z1) = ((x0 + count).min(cells), (z0 + count).min(cells));
        Aabb::new(
            v3(
                self.origin.x + x0 as f32 * self.cell,
                lo,
                self.origin.z + z0 as f32 * self.cell,
            ),
            v3(
                self.origin.x + x1 as f32 * self.cell,
                hi,
                self.origin.z + z1 as f32 * self.cell,
            ),
        )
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
        let inv = inverse_dir(dir);
        let mut best: Option<ShapeHit> = None;
        let top = self.levels.len() - 1;
        let (side, _) = self.levels[top];
        for z in 0..side {
            for x in 0..side {
                self.descend(top, x, z, radius, origin, dir, inv, max, &mut best);
            }
        }
        best
    }

    #[allow(clippy::too_many_arguments)]
    fn descend(
        &self,
        level: usize,
        x: usize,
        z: usize,
        radius: f32,
        origin: Vec3,
        dir: Vec3,
        inv: Vec3,
        max: f32,
        best: &mut Option<ShapeHit>,
    ) {
        let (side, data) = &self.levels[level];
        if x >= *side || z >= *side {
            return;
        }
        let span = TILE << level;
        let reach = best.map_or(max, |b| b.t);
        let node = self
            .cell_box(x * span, z * span, span, data[z * side + x])
            .expand(radius);
        if node.ray_entry(origin, inv, reach).is_none() {
            return;
        }
        if level > 0 {
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                self.descend(
                    level - 1,
                    x * 2 + dx,
                    z * 2 + dz,
                    radius,
                    origin,
                    dir,
                    inv,
                    max,
                    best,
                );
            }
            return;
        }
        let cells = self.res - 1;
        for cz in z * TILE..((z + 1) * TILE).min(cells) {
            for cx in x * TILE..((x + 1) * TILE).min(cells) {
                let reach = best.map_or(max, |b| b.t);
                if self
                    .cell_box(cx, cz, 1, self.cell_range(cx, cz))
                    .expand(radius)
                    .ray_entry(origin, inv, reach)
                    .is_none()
                {
                    continue;
                }
                for (k, tri) in self.triangles(cx, cz).into_iter().enumerate() {
                    let reach = best.map_or(max, |b| b.t);
                    let normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
                    let hit = intersect_ray_triangle(origin, dir, tri)
                        .filter(|&(t, ..)| t > 0.0 && t < reach)
                        .map(|(t, ..)| ShapeHit {
                            t,
                            point: origin + dir * t,
                            normal,
                            feature: 0,
                        });
                    if let Some(mut h) = hit {
                        h.feature = ((cz * cells + cx) * 2 + k) as u32;
                        *best = Some(h);
                    }
                }
            }
        }
    }

    /// Whether `volume` touches the surface. A volume wholly under the ground does not: PhysX 4
    /// heightfields have no thickness (vanilla's `CheckInsideAnyCollider` adds a height test for this).
    pub(crate) fn overlaps(&self, volume: &Volume) -> bool {
        let b = volume.aabb();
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
        let clamp = |v: f32| (v.max(0.0) as usize).min(cells - 1);
        for z in clamp(z0)..=clamp(z1) {
            for x in clamp(x0)..=clamp(x1) {
                let (lo, hi) = self.cell_range(x, z);
                if b.max.y < lo || b.min.y > hi {
                    continue;
                }
                if self
                    .triangles(x, z)
                    .iter()
                    .any(|tri| volume.separation(tri) <= 0.0)
                {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;

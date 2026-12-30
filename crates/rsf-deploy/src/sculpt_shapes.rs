//! `SDFSet`'s shapes on a sculpture's voxels (`SDFChunkJobs`), and the ones `BaseSculpture.applyrandomshapes` draws.

use std::collections::VecDeque;

use crate::sculpt::{ISO, clear_boundaries};

type V3 = [f32; 3];
type Q4 = [f32; 4];

/// `QuantizedFloatData3DArray.MaxValue`
const MAX_VALUE: f32 = 2.5;

/// `UnityEngine.Random`, as `PopulateWithRandomShapes` uses it.
pub trait Draws {
    fn value(&mut self) -> f32;
    fn range(&mut self, min: f32, max: f32) -> f32;
    fn range_int(&mut self, min: i32, max: i32) -> i32;
    fn rotation_uniform(&mut self) -> Q4;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Sphere,
    Aabb,
    Obb,
    Cylinder,
    Capsule,
    Cone,
    HexPrism,
}

struct Shape {
    kind: Kind,
    additive: bool,
    smoothing: f32,
    position: V3,
    extents: V3,
    rotation: Q4,
}

fn map(a: V3, b: V3, f: impl Fn(f32, f32) -> f32) -> V3 {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

fn sub(a: V3, b: V3) -> V3 {
    map(a, b, |x, y| x - y)
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(v: &[f32]) -> f32 {
    v.iter().map(|c| c * c).sum::<f32>().sqrt()
}

/// `math.rotate`
fn rotate(q: Q4, v: V3) -> V3 {
    let u = [q[0], q[1], q[2]];
    let t = cross(u, v).map(|c| 2.0 * c);
    let c = cross(u, t);
    [v[0] + q[3] * t[0] + c[0], v[1] + q[3] * t[1] + c[1], v[2] + q[3] * t[2] + c[2]]
}

/// `length(max(x, 0)) + min(cmax(x), 0)`
fn box_distance(x: &[f32]) -> f32 {
    let outside = x.iter().map(|c| c.max(0.0) * c.max(0.0)).sum::<f32>().sqrt();
    outside + x.iter().copied().fold(f32::MIN, f32::max).min(0.0)
}

impl Shape {
    /// port: Shape.GetBounds — (min, max)
    fn bounds(&self) -> (V3, V3) {
        let num = 4.0 * self.smoothing + 1.0;
        let [x, y, z] = self.extents;
        let half = match self.kind {
            Kind::Sphere => [x + num; 3],
            Kind::Aabb => return self.around([x + num, y + num, z + num]),
            Kind::Obb => [x + num, y + num, z + num],
            Kind::Cylinder | Kind::Cone => [x + num, y + num, x + num],
            Kind::Capsule => [x + num, y + x + num, x + num],
            Kind::HexPrism => {
                let r = x * 1.154_700_5;
                [r + num, r + num, y + num]
            }
        };
        if self.kind == Kind::Sphere {
            return self.around(half);
        }
        let axis = |i: usize| {
            let mut a = [0.0; 3];
            a[i] = 1.0;
            rotate(self.rotation, a).map(|c| c * half[i])
        };
        let (r, u, f) = (axis(0), axis(1), axis(2));
        self.around([0, 1, 2].map(|i| r[i].abs() + u[i].abs() + f[i].abs()))
    }

    fn around(&self, half: V3) -> (V3, V3) {
        (sub(self.position, half), map(self.position, half, |p, h| p + h))
    }

    /// port: Shape.SphereDistance
    /// port: Shape.AABBDistance
    /// port: Shape.OBBDistance
    /// port: Shape.CylinderDistance
    /// port: Shape.CapsuleDistance
    /// port: Shape.ConeDistance
    /// port: Shape.HexPrismDistance
    fn distance(&self, p: V3) -> f32 {
        let [ex, ey, _] = self.extents;
        let [qx, qy, qz, qw] = self.rotation;
        let from = sub(p, self.position);
        let local = || rotate([-qx, -qy, -qz, qw], from);
        match self.kind {
            Kind::Sphere => length(&from) - ex,
            Kind::Aabb => box_distance(&map(from, self.extents, |f, e| f.abs() - e)),
            Kind::Obb => {
                let round = self.extents.iter().copied().fold(f32::MAX, f32::min) * 0.25;
                box_distance(&map(local(), self.extents, |f, e| f.abs() - e + round)) - round
            }
            Kind::Cylinder => {
                let l = local();
                box_distance(&[length(&[l[0], l[2]]) - ex, l[1].abs() - ey])
            }
            Kind::Capsule => {
                let l = local();
                // clamp-ok: extents are positive
                length(&[l[0], l[1] -l[1].clamp(-ey, ey), l[2]]) - ex
            }
            Kind::Cone => cone(local(), ex, ey),
            Kind::HexPrism => hex_prism(local(), ex, ey),
        }
    }
}

fn cone(l: V3, ex: f32, ey: f32) -> f32 {
    let q = [length(&[l[0], l[2]]), l[1]];
    let k2 = [-ex, 2.0 * ey];
    let ca = [q[0] - q[0].min(if q[1] < 0.0 { ex } else { 0.0 }), q[1].abs() - ey];
    let t = (((0.0 - q[0]) * k2[0] + (ey - q[1]) * k2[1]) / (k2[0] * k2[0] + k2[1] * k2[1])).clamp(0.0, 1.0);
    let cb = [q[0] + k2[0] * t, q[1] - ey + k2[1] * t];
    let sign = if cb[0] < 0.0 && ca[1] < 0.0 { -1.0 } else { 1.0 };
    sign * (ca[0] * ca[0] + ca[1] * ca[1]).min(cb[0] * cb[0] + cb[1] * cb[1]).sqrt()
}

fn hex_prism(l: V3, ex: f32, ey: f32) -> f32 {
    let k = [-0.866_025_4_f32, 0.5, 0.577_35];
    let [mut x, mut y, z] = l.map(f32::abs);
    let d = 2.0 * (k[0] * x + k[1] * y).min(0.0);
    (x, y) = (x - d * k[0], y - d * k[1]);
    let side = y - ex;
    // `math.sign(0)` is 0, `signum`'s is 1.
    let sign = if side == 0.0 { 0.0 } else { side.signum() };
    // clamp-ok: extents are positive
    box_distance(&[length(&[x - x.clamp(-k[2] * ex, k[2] * ex), side]) * sign, z - ey])
}

/// port: QuantizedFloatData3DArray.Compress — as Burst folds it (`FloatMode.Fast`, AVX2 code of lib_burst_generated.so).
fn compress(f: f32) -> u8 {
    f.mul_add(51.0, 127.5) as u8 // as-ok: saturating is vanilla's Clamp(0, 255); distances are finite
}

/// port: CalculateDistanceFieldJob.Decompress — folded as [`compress`] is.
fn decompress(b: u8) -> f32 {
    f32::from(b).mul_add(5.0 / 255.0, -2.5)
}

fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    let k = k * 4.0;
    let n = (k - (a - b).abs()).max(0.0);
    a.min(b) - n * n * 0.25 / k
}

/// port: CalculateDistanceFieldJob.Apply
fn apply(cells: &mut [u8], grid: [usize; 3], s: &Shape) {
    let (lo, hi) = s.bounds();
    if (0..3).any(|i| lo[i] > grid[i] as f32 || hi[i] < 0.0) {
        return;
    }
    let min = lo.map(|c| c.floor().max(0.0) as usize); // as-ok: not negative
    let max = [0, 1, 2].map(|i| (grid[i] - 1).min(hi[i].ceil() as usize)); // as-ok: not negative, checked above
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                let d = s.distance([x as f32, y as f32, z as f32]);
                if d > MAX_VALUE {
                    continue;
                }
                let cell = &mut cells[x + grid[0] * (y + grid[1] * z)];
                *cell = match (s.smoothing > 0.0, s.additive) {
                    (true, true) => compress(smooth_min(decompress(*cell), d, s.smoothing)),
                    (true, false) => compress(-smooth_min(d, -decompress(*cell), s.smoothing)),
                    (false, true) => compress(d).min(*cell),
                    (false, false) => (255 - compress(d)).max(*cell),
                };
            }
        }
    }
}

/// port: CleanupIslandsJob.Execute — what no longer stands on the bottom layer is emptied.
fn cleanup_islands(cells: &mut [u8], [w, h, d]: [usize; 3]) {
    let mut touched = vec![false; cells.len()];
    let mut queue = VecDeque::new();
    for z in 1..=d - 2 {
        for x in 1..=w - 2 {
            touched[x + z * w * h] = true;
            queue.push_back([x, 0, z]);
        }
    }
    while let Some([x, y, z]) = queue.pop_front() {
        let near = [
            (x > 1).then(|| [x - 1, y, z]),
            (x < w - 2).then(|| [x + 1, y, z]),
            (y > 1).then(|| [x, y - 1, z]),
            (y < h - 2).then(|| [x, y + 1, z]),
            (z > 1).then(|| [x, y, z - 1]),
            (z < d - 2).then(|| [x, y, z + 1]),
        ];
        for [x, y, z] in near.into_iter().flatten() {
            let i = x + w * (y + h * z);
            if !std::mem::replace(&mut touched[i], true) && cells[i] < ISO {
                queue.push_back([x, y, z]);
            }
        }
    }
    for (cell, _) in cells.iter_mut().zip(touched).filter(|(_, t)| !t) {
        *cell = 255;
    }
}

/// port: BaseSculpture.PopulateWithRandomShapes — on the voxels it has: all above layer 10 goes, then 6 to 11 shapes.
pub fn populate_with_random_shapes(cells: &mut [u8], grid: [usize; 3], rng: &mut impl Draws) {
    let size = grid.map(|n| n as f32);
    let center = size.map(|n| n * 0.5);
    let least = center.iter().copied().fold(f32::MAX, f32::min);
    let above = size[1] - 10.0;
    let mut shapes = vec![Shape {
        kind: Kind::Aabb,
        additive: false,
        smoothing: 0.0,
        position: [center[0], 10.0 + above, center[2]],
        extents: [center[0] * 2.0, above, center[2] * 2.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
    }];
    for _ in 0..rng.range_int(6, 12) {
        let x = center[0] + rng.range(-0.7, 0.7) * center[0];
        let y = rng.range(2.0, 10.0 + center[1] * 0.5);
        let z = center[2] + rng.range(-0.7, 0.7) * center[2];
        let extents = [rng.range(0.15, 0.4), rng.range(0.15, 0.4), rng.range(0.15, 0.4)].map(|e| e * least);
        let rotation = rng.rotation_uniform();
        let radius = extents.iter().copied().fold(f32::MAX, f32::min);
        // `SDFSet.SmoothingForRadius`
        let smoothing = (rng.value() * 0.15 * radius).min(0.625);
        let kind = match rng.range_int(0, 7) {
            0 => Kind::Sphere,
            1 => Kind::Aabb,
            2 => Kind::Obb,
            3 => Kind::Cylinder,
            4 => Kind::Capsule,
            5 => Kind::Cone,
            _ => Kind::HexPrism,
        };
        shapes.push(Shape { kind, additive: true, smoothing, position: [x, y, z], extents, rotation });
    }
    for s in &shapes {
        apply(cells, grid, s);
    }
    cleanup_islands(cells, grid);
    clear_boundaries(cells, grid);
}

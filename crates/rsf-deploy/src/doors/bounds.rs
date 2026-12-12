//! UnityEngine `Bounds` (center + extents, every op through `SetMinMax`) and the `Matrix4x4` ops
//! the door nav-gate measure uses.

pub type V3 = [f32; 3];
/// Row-major `Matrix4x4` (`m[row][col]`).
pub type Mat4 = [[f32; 4]; 4];

fn zip(a: V3, b: V3, f: impl Fn(f32, f32) -> f32) -> V3 {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bounds {
    pub center: V3,
    pub extents: V3,
}

impl Bounds {
    /// `new Bounds(center, size)`
    pub fn new(center: V3, size: V3) -> Self {
        Self { center, extents: size.map(|s| s * 0.5) }
    }

    pub fn min(&self) -> V3 {
        zip(self.center, self.extents, |c, e| c - e)
    }

    pub fn max(&self) -> V3 {
        zip(self.center, self.extents, |c, e| c + e)
    }

    pub fn size(&self) -> V3 {
        self.extents.map(|e| e * 2.0)
    }

    pub fn set_min_max(&mut self, min: V3, max: V3) {
        self.extents = zip(max, min, |a, b| (a - b) * 0.5);
        self.center = zip(min, self.extents, |m, e| m + e);
    }

    /// `Encapsulate(Vector3)`
    pub fn encapsulate_point(&mut self, p: V3) {
        let (lo, hi) = (self.min(), self.max());
        self.set_min_max(zip(lo, p, f32::min), zip(hi, p, f32::max));
    }

    /// `Encapsulate(Bounds)`: its min corner, then its max corner.
    pub fn encapsulate(&mut self, o: &Bounds) {
        self.encapsulate_point(o.min());
        self.encapsulate_point(o.max());
    }
}

// Matrix4x4's managed sums evaluate in double under Mono, as rsf_nav::build::tile::mul_point.
fn d(x: f32) -> f64 {
    f64::from(x)
}

/// `Matrix4x4.MultiplyPoint3x4`
pub fn multiply_point3x4(m: &Mat4, p: V3) -> V3 {
    let r = |i: usize| (d(m[i][0]) * d(p[0]) + d(m[i][1]) * d(p[1]) + d(m[i][2]) * d(p[2]) + d(m[i][3])) as f32;
    [r(0), r(1), r(2)]
}

/// `Matrix4x4.MultiplyVector`
pub fn multiply_vector(m: &Mat4, v: V3) -> V3 {
    let r = |i: usize| (d(m[i][0]) * d(v[0]) + d(m[i][1]) * d(v[1]) + d(m[i][2]) * d(v[2])) as f32;
    [r(0), r(1), r(2)]
}

/// `Matrix4x4 * Matrix4x4`
pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut r = [[0.0; 4]; 4];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = (d(a[i][0]) * d(b[0][j]) + d(a[i][1]) * d(b[1][j]) + d(a[i][2]) * d(b[2][j]) + d(a[i][3]) * d(b[3][j])) as f32;
        }
    }
    r
}

/// port: BoundsEx.Transform — the center through the matrix, extents as the abs sum of the
/// transformed axes.
pub fn transform(b: &Bounds, m: &Mat4) -> Bounds {
    crate::env::mark("BoundsEx.Transform");
    let center = multiply_point3x4(m, b.center);
    let e = b.extents;
    let v1 = multiply_vector(m, [e[0], 0.0, 0.0]);
    let v2 = multiply_vector(m, [0.0, e[1], 0.0]);
    let v3 = multiply_vector(m, [0.0, 0.0, e[2]]);
    let ext = [0, 1, 2].map(|i| v1[i].abs() + v2[i].abs() + v3[i].abs());
    Bounds { center, extents: ext }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

    #[test]
    fn encapsulate_grows_both_corners() {
        let mut a = Bounds::new([0.0; 3], [2.0; 3]);
        a.encapsulate(&Bounds::new([3.0, 0.0, 0.0], [2.0; 3]));
        assert_eq!((a.min(), a.max()), ([-1.0; 3], [4.0, 1.0, 1.0]));
    }

    #[test]
    fn transform_rotated_90_about_y_swaps_x_z() {
        let m: Mat4 = [[0.0, 0.0, 1.0, 5.0], [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        let b = Bounds { center: [1.0, 0.0, 0.0], extents: [1.0, 2.0, 3.0] };
        let t = transform(&b, &m);
        assert_eq!(t.center, [5.0, 0.0, -1.0]);
        assert_eq!(t.extents, [3.0, 2.0, 1.0]);
        assert_eq!(mul(&ID, &m), m);
    }
}

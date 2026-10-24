//! The reference camera as Unity builds it on D3D11 for a render texture: `worldToCameraMatrix`
//! (right-handed view, looks down -z) and `GL.GetGPUProjectionMatrix(p, true)`: reversed Z and Y
//! flipped, so target row 0 is the scene's bottom, front faces turn counter-clockwise and
//! `_ProjectionParams.x` is -1. RRP's fullscreen passes assume exactly this (their vertex-id
//! triangle maps screen UV to texel rows only with x = -1).

use fidelity::drawlist::Camera;

pub type M4 = [[f32; 4]; 4];

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [[0.0; 4]; 4];
    for (r, row) in o.iter_mut().enumerate() {
        for (c, x) in row.iter_mut().enumerate() {
            *x = (0..4).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    o
}

/// Rotation matrix of a unit quaternion (x, y, z, w).
fn rotation([x, y, z, w]: [f32; 4]) -> [[f32; 3]; 3] {
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// Inverse of a rigid or scaled affine matrix (last row 0 0 0 1), via the 3x3 inverse.
pub fn affine_inverse(m: &M4) -> M4 {
    let a = |r: usize, c: usize| m[r][c];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1))
        - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    let k = if det.abs() > 1e-20 { 1.0 / det } else { 0.0 };
    // Cyclic cofactors: inv[r][c] = cofactor(c, r) / det.
    let lin: [[f32; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let (r1, r2) = ((c + 1) % 3, (c + 2) % 3);
            let (c1, c2) = ((r + 1) % 3, (r + 2) % 3);
            (a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1)) * k
        })
    });
    std::array::from_fn(|r| match r {
        3 => [0.0, 0.0, 0.0, 1.0],
        _ => {
            let t = -(0..3).map(|c| lin[r][c] * m[c][3]).sum::<f32>();
            [lin[r][0], lin[r][1], lin[r][2], t]
        }
    })
}

/// General 4x4 inverse (Gauss-Jordan with partial pivoting); zero for a singular matrix.
pub fn inverse(m: &M4) -> M4 {
    let mut a: [[f64; 8]; 4] = [[0.0; 8]; 4];
    for r in 0..4 {
        for c in 0..4 {
            a[r][c] = f64::from(m[r][c]);
        }
        a[r][4 + r] = 1.0;
    }
    for col in 0..4 {
        let pivot = (col..4)
            .max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))
            .unwrap_or(col);
        if a[pivot][col].abs() < 1e-30 {
            return [[0.0; 4]; 4];
        }
        a.swap(col, pivot);
        let p = a[col][col];
        a[col].iter_mut().for_each(|v| *v /= p);
        for r in (0..4).filter(|&r| r != col) {
            let k = a[r][col];
            let row = a[col];
            a[r].iter_mut().zip(row).for_each(|(v, x)| *v -= k * x);
        }
    }
    std::array::from_fn(|r| std::array::from_fn(|c| a[r][4 + c] as f32))
}

pub struct CameraMats {
    pub pos: [f32; 3],
    /// Unity camera's localToWorld (left-handed, +z forward): `unity_CameraToWorld`.
    pub camera_to_world: M4,
    /// `worldToCameraMatrix` = diag(1, 1, -1) * inverse(localToWorld): `unity_MatrixV`.
    pub view: M4,
    pub proj: M4,
    pub view_proj: M4,
    pub near: f32,
    pub far: f32,
    pub width: u32,
    pub height: u32,
}

impl CameraMats {
    pub fn new(c: &Camera, near: f32, far: f32) -> Self {
        let r = rotation(c.rotation);
        let [px, py, pz] = c.pos;
        let camera_to_world = [
            [r[0][0], r[0][1], r[0][2], px],
            [r[1][0], r[1][1], r[1][2], py],
            [r[2][0], r[2][1], r[2][2], pz],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut view = affine_inverse(&camera_to_world);
        view[2] = view[2].map(|v| -v);
        let tan_half = (c.fov_v.to_radians() * 0.5).tan();
        let aspect = c.width as f32 / c.height as f32;
        let f = 1.0 / tan_half;
        let proj = [
            [f / aspect, 0.0, 0.0, 0.0],
            [0.0, -f, 0.0, 0.0],
            [0.0, 0.0, near / (far - near), near * far / (far - near)],
            [0.0, 0.0, -1.0, 0.0],
        ];
        Self {
            pos: c.pos,
            camera_to_world,
            view,
            view_proj: mul(&proj, &view),
            proj,
            near,
            far,
            width: c.width,
            height: c.height,
        }
    }

    /// Reversed-Z device depth of a point at eye distance `d` along the view axis.
    #[cfg(test)]
    fn device_depth(&self, d: f32) -> f32 {
        (self.near * self.far / d - self.near) / (self.far - self.near)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &M4, p: [f32; 3]) -> [f32; 4] {
        let v = [p[0], p[1], p[2], 1.0];
        [0, 1, 2, 3].map(|r| (0..4).map(|k| m[r][k] * v[k]).sum())
    }

    fn cam(yaw_deg: f32) -> Camera {
        let h = yaw_deg.to_radians() * 0.5;
        Camera {
            pos: [10.0, 5.0, -3.0],
            rotation: [0.0, h.sin(), 0.0, h.cos()],
            fov_v: 60.0,
            width: 1600,
            height: 900,
            near: 0.1,
        }
    }

    #[test]
    fn a_point_ahead_lands_mid_screen_at_its_depth() {
        let m = CameraMats::new(&cam(90.0), 0.2, 1500.0);
        // Unity yaw 90 looks along +x.
        let c = apply(&m.view_proj, [30.0, 5.0, -3.0]);
        let (x, y, z) = (c[0] / c[3], c[1] / c[3], c[2] / c[3]);
        assert!(x.abs() < 1e-5 && y.abs() < 1e-5, "{x} {y}");
        assert!((z - m.device_depth(20.0)).abs() < 1e-6, "{z}");
        assert!((m.device_depth(0.2) - 1.0).abs() < 1e-6 && m.device_depth(1500.0).abs() < 1e-6);
    }

    #[test]
    fn right_stays_right_and_up_goes_to_negative_ndc_y() {
        let m = CameraMats::new(&cam(0.0), 0.2, 1500.0);
        let right = apply(&m.view_proj, [11.0, 5.0, 7.0]);
        let up = apply(&m.view_proj, [10.0, 6.0, 7.0]);
        assert!(right[0] / right[3] > 0.0 && up[1] / up[3] < 0.0);
    }

    #[test]
    fn affine_inverse_inverts() {
        let m = CameraMats::new(&cam(37.0), 0.2, 1500.0);
        let check = |id: M4| {
            for (r, row) in id.iter().enumerate() {
                for (c, v) in row.iter().enumerate() {
                    assert!((v - if r == c { 1.0 } else { 0.0 }).abs() < 1e-4, "{id:?}");
                }
            }
        };
        check(mul(&m.camera_to_world, &affine_inverse(&m.camera_to_world)));
        check(mul(&m.view_proj, &inverse(&m.view_proj)));
    }
}

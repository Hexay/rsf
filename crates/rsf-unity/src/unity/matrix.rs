//! `Matrix4x4` (rows: `m[r][c]` = `m{r}{c}`) and Assembly-CSharp's `BoundsEx.Transform`. Products and
//! equality are managed (Mono-wide); TRS and `rotation` are UnityPlayer.so's `MatrixScripting`
//! (oracle rows `m_trs`, `m_mul_m`, `m_eq`, `m_mul_v4`, `bounds_transform`).
// the player's `ucomiss` branches: NaN takes the `!(a > b)` side
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use rsf_physics::{Quat, Vec3, v3};

use super::{Rows3x4, Vec4, multiply_point_3x4, multiply_vector};

pub type Matrix4x4 = [[f32; 4]; 4];

fn wide(v: f32) -> f64 {
    v as f64
}

/// port: Matrix4x4.TRS (`QuaternionToMatrix`, columns scaled, translation in column 3)
#[cover]
pub fn trs(pos: Vec3, q: Quat, s: Vec3) -> Matrix4x4 {
    let (x, y, z) = (q.x * 2.0, q.y * 2.0, q.z * 2.0);
    let (xx, yy, zz) = (q.x * x, q.y * y, q.z * z);
    let (xy, xz, yz) = (q.x * y, q.x * z, q.y * z);
    let (wx, wy, wz) = (q.w * x, q.w * y, q.w * z);
    [
        [(1.0 - (yy + zz)) * s.x, (xy - wz) * s.y, (xz + wy) * s.z, pos.x],
        [(xy + wz) * s.x, (1.0 - (xx + zz)) * s.y, (yz - wx) * s.z, pos.y],
        [(xz - wy) * s.x, (yz + wx) * s.y, (1.0 - (xx + yy)) * s.z, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// `c2 · (c0 × c1)` in the player's lane order: `(x + y) + z`.
fn det3(c: &[Vec3; 3]) -> f32 {
    let x = c[1].z * c[0].y - c[0].z * c[1].y;
    let y = c[1].x * c[0].z - c[0].x * c[1].z;
    let z = c[1].y * c[0].x - c[0].y * c[1].x;
    (x * c[2].x + y * c[2].y) + z * c[2].z
}

/// port: Matrix4x4.rotation (get) — the upper 3x3 as is when its determinant is 1 within 1e-6, else
/// with unit columns when that makes it so; a singular or mirrored matrix takes the player's SVD
/// rotation (`generated::matrix_svd`, fed the full columns: row 3 rides in lane 3).
#[cover]
pub fn rotation(m: &Matrix4x4) -> Quat {
    const EPS: f32 = 1e-6;
    let mut c = [v3(m[0][0], m[1][0], m[2][0]), v3(m[0][1], m[1][1], m[2][1]), v3(m[0][2], m[1][2], m[2][2])];
    let det = det3(&c);
    if !(EPS > (1.0 - det).abs()) {
        let unit = c.map(|v| {
            let k = 1.0 / ((v.x * v.x + v.y * v.y) + v.z * v.z).sqrt();
            v3(v.x * k, v.y * k, v.z * k)
        });
        if det.abs() > EPS && EPS > (1.0 - det3(&unit)).abs() {
            c = unit;
        } else {
            let cols: [[u32; 4]; 3] = std::array::from_fn(|k| [m[0][k], m[1][k], m[2][k], m[3][k]].map(f32::to_bits));
            let q = super::generated::matrix_svd::svd_rotation(cols);
            c = super::generated::matrix_svd::quat_columns(q).map(|l| v3(f32::from_bits(l[0]), f32::from_bits(l[1]), f32::from_bits(l[2])));
        }
    }
    super::native::matrix_to_quaternion(&c)
}

/// port: Matrix4x4.op_Multiply(Matrix4x4,Matrix4x4)
#[cover]
pub fn mul(a: &Matrix4x4, b: &Matrix4x4) -> Matrix4x4 {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).fold(0.0, |s, k| s + wide(a[r][k]) * wide(b[k][c])) as f32))
}

/// port: Matrix4x4.op_Multiply(Matrix4x4,Vector4)
#[cover]
pub fn mul_v4(m: &Matrix4x4, v: Vec4) -> Vec4 {
    let a = v.to_array();
    let [x, y, z, w] = std::array::from_fn(|r| (0..4).fold(0.0, |s, k| s + wide(m[r][k]) * wide(a[k])) as f32);
    Vec4 { x, y, z, w }
}

/// port: Matrix4x4.MultiplyPoint — projective: x, y, z times `1 / w`.
#[cover]
pub fn multiply_point(m: &Matrix4x4, p: Vec3) -> Vec3 {
    let row = |r: &[f32; 4]| (wide(r[0]) * wide(p.x) + wide(r[1]) * wide(p.y) + wide(r[2]) * wide(p.z) + wide(r[3])) as f32;
    let k = 1.0 / row(&m[3]);
    v3(row(&m[0]) * k, row(&m[1]) * k, row(&m[2]) * k)
}

/// port: Matrix4x4.op_Equality — per column `Vector4 ==` (squared distance below 1e-10).
#[cover]
pub fn eq(a: &Matrix4x4, b: &Matrix4x4) -> bool {
    (0..4).all(|c| {
        let d: [f32; 4] = std::array::from_fn(|r| a[r][c] - b[r][c]);
        ((0..4).fold(0.0, |s, k| s + wide(d[k]) * wide(d[k])) as f32) < 9.9999994e-11
    })
}

fn rows3(m: &Matrix4x4) -> Rows3x4 {
    [m[0], m[1], m[2]]
}

/// A `UnityEngine.Bounds`: `center` and `extents` (half the size).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub center: Vec3,
    pub extents: Vec3,
}

/// port: BoundsEx.Transform — the center through the matrix, extents as the abs sum of the
/// transformed axis extents.
#[cover]
pub fn bounds_transform(b: Bounds, m: &Matrix4x4) -> Bounds {
    let r = rows3(m);
    let center = multiply_point_3x4(&r, b.center);
    let e = b.extents;
    let (x, y, z) = (multiply_vector(&r, v3(e.x, 0.0, 0.0)), multiply_vector(&r, v3(0.0, e.y, 0.0)), multiply_vector(&r, v3(0.0, 0.0, e.z)));
    let sum = |a: f32, b: f32, c: f32| (wide(a.abs()) + wide(b.abs()) + wide(c.abs())) as f32;
    Bounds { center, extents: v3(sum(x.x, y.x, z.x), sum(x.y, y.y, z.y), sum(x.z, y.z, z.z)) }
}

/// Identity, for building matrices by hand.
pub const IDENTITY: Matrix4x4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

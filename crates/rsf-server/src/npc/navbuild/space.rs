//! A moving independent navmesh's nav space matrices (`IndependantNavmesh.buildTimeTransform`,
//! its `inverse`, the transform's `localToWorldMatrix`/`worldToLocalMatrix`). Each one matched
//! vanilla's bits on the four ghost ships (probe `out/npc37/vxform`, scratch `npc37/xf.py`); only
//! zero signs differ, which no product sees.

use rsf_ai::agent::space::NavSpace;
use rsf_nav::build::tile::Mat4;
use rsf_physics::library::Trs;
use rsf_physics::{Vec3, quat, v3};

/// port: UnityEngine.Matrix4x4.Inverse — native `InvertMatrix4x4_Full`, Mesa's Gauss-Jordan with
/// partial pivoting, per-op f32. `None` when singular.
#[crate::probe::hit]
pub fn inverse(m: &Mat4) -> Option<Mat4> {
    let mut w = [[0.0f32; 8]; 4];
    for (r, row) in w.iter_mut().enumerate() {
        for (x, col) in row[..4].iter_mut().zip(m) {
            *x = col[r];
        }
        row[4 + r] = 1.0;
    }
    let mut o = [0usize, 1, 2, 3];
    let pivot = |w: &[[f32; 8]; 4], o: &mut [usize; 4], col: usize| {
        for i in (col + 1..4).rev() {
            if w[o[i]][col].abs() > w[o[i - 1]][col].abs() {
                o.swap(i, i - 1);
            }
        }
    };
    for col in 0..3 {
        pivot(&w, &mut o, col);
        let p = w[o[col]];
        if p[col] == 0.0 {
            return None;
        }
        let ms: Vec<f32> = o[col + 1..].iter().map(|&r| w[r][col] / p[col]).collect();
        for (c, &s) in p.iter().enumerate().skip(col + 1) {
            // Mesa skips the identity half's zero entries, except for the third variable
            if c >= 4 && s == 0.0 && col < 2 {
                continue;
            }
            for (&m, &r) in ms.iter().zip(&o[col + 1..]) {
                w[r][c] -= m * s;
            }
        }
    }
    let [r0, r1, r2, r3] = o;
    if w[r3][3] == 0.0 {
        return None;
    }
    let s = 1.0 / w[r3][3];
    w[r3][4..].iter_mut().for_each(|x| *x *= s);
    // back substitution: row's right half = s·(row − src·m), or row − src·m without s
    let sub = |w: &mut [[f32; 8]; 4], r: usize, src: usize, m: f32, s: Option<f32>| {
        let from = w[src];
        for (x, f) in w[r][4..].iter_mut().zip(&from[4..]) {
            *x = s.map_or(*x - f * m, |s| s * (*x - f * m));
        }
    };
    let (m2, s2) = (w[r2][3], 1.0 / w[r2][2]);
    sub(&mut w, r2, r3, m2, Some(s2));
    let (m1, m0) = (w[r1][3], w[r0][3]);
    sub(&mut w, r1, r3, m1, None);
    sub(&mut w, r0, r3, m0, None);
    let (m1, s1, m0) = (w[r1][2], 1.0 / w[r1][1], w[r0][2]);
    sub(&mut w, r1, r2, m1, Some(s1));
    sub(&mut w, r0, r2, m0, None);
    let (m0, s0) = (w[r0][1], 1.0 / w[r0][0]);
    sub(&mut w, r0, r1, m0, Some(s0));
    let mut out = [[0.0; 4]; 4];
    for (k, &r) in o.iter().enumerate() {
        for (col, x) in out.iter_mut().zip(&w[r][4..]) {
            col[k] = *x;
        }
    }
    Some(out)
}

/// port: UnityEngine.Transform.get_worldToLocalMatrix — a root transform without scale:
/// `Rᵀ` and `Rᵀ·(−p)`, per-op f32 left to right.
#[crate::probe::hit]
pub fn world_to_local(p: Vec3, rot: [f32; 4]) -> Mat4 {
    let r = super::matrix::trs(&Trs { position: v3(0.0, 0.0, 0.0), rotation: quat(rot[0], rot[1], rot[2], rot[3]), scale: v3(1.0, 1.0, 1.0) });
    let n = [-p.x, -p.y, -p.z];
    let mut m = [[0.0; 4]; 4];
    for (i, ri) in r.iter().take(3).enumerate() {
        for (col, &x) in m.iter_mut().zip(&ri[..3]) {
            col[i] = x;
        }
        m[3][i] = ri[0] * n[0] + ri[1] * n[1] + ri[2] * n[2];
    }
    m[3][3] = 1.0;
    m
}

/// The nav space of a moving navmesh built at root pose `p`/`rot` that has not moved since.
pub fn at_build(p: Vec3, rot: [f32; 4]) -> Option<NavSpace> {
    let build = super::matrix::trs(&Trs { position: p, rotation: quat(rot[0], rot[1], rot[2], rot[3]), scale: v3(1.0, 1.0, 1.0) });
    Some(NavSpace { build, build_inv: inverse(&build)?, local_to_world: build, world_to_local: world_to_local(p, rot) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(b: u32) -> f32 {
        f32::from_bits(b)
    }

    /// Ghost ship 5768 in out/npc37/vxform: its `worldToLocalMatrix` and `buildTimeTransform.inverse`.
    #[test]
    fn ghost_ship_matrices_match_vanilla() {
        let p = v3(f(0xc58b9b50), 0.0, f(0xc40e0060));
        let rot = [-0.0, f(0x3eb0d853), -0.0, f(0x3f703e9d)];
        let s = at_build(p, rot).unwrap();
        let want = [0x3f42eaec, 0x0, 0xbf25f60f, 0x453d93f0, 0x0, 0x3f800000, 0x0, 0x0, 0x3f25f60f, 0x0, 0x3f42eaec, 0x45500a3a];
        for (k, &b) in want.iter().enumerate() {
            assert_eq!(s.world_to_local[k % 4][k / 4], f(b), "w2l m{}{}", k / 4, k % 4);
        }
        let want = [0x3f42eaeb, 0x0, 0xbf25f610, 0x453d93ee, 0x0, 0x3f800000, 0x0, 0x0, 0x3f25f60f, 0x0, 0x3f42eaec, 0x45500a3b];
        for (k, &b) in want.iter().enumerate() {
            assert_eq!(s.build_inv[k % 4][k / 4], f(b), "inverse m{}{}", k / 4, k % 4);
        }
    }
}

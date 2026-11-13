//! PhysX 4.1's GJK simplex without support indices (gjk/GuGJKSimplex.h/.cpp, `getClosestPoint`,
//! common/GuBarycentricCoordinates.cpp), in SSE2 arithmetic (`aos`).

use super::aos::{cross, dot, neg, normalize, scale};
use crate::math::Vec3;

/// `Q` (Minkowski points), `A` and `B` (their support points), `size` in use.
pub(crate) struct Simplex {
    pub q: [Vec3; 4],
    pub a: [Vec3; 4],
    pub b: [Vec3; 4],
    pub size: usize,
}

impl Simplex {
    pub fn new(q: Vec3, a: Vec3, b: Vec3) -> Self {
        let z = Vec3::ZERO;
        Simplex { q: [q, z, z, z], a: [a, z, z, z], b: [b, z, z, z], size: 1 }
    }

    pub fn push(&mut self, q: Vec3, a: Vec3, b: Vec3) {
        let k = self.size;
        (self.q[k], self.a[k], self.b[k]) = (q, a, b);
        self.size += 1;
    }

    /// `gjkRaycast`'s move of B: the first three B points shift, their Q follow.
    pub fn shift(&mut self, off: Vec3) {
        for k in 0..3 {
            self.b[k] = self.b[k] + off;
            self.q[k] = self.a[k] - self.b[k];
        }
    }

    fn keep(&mut self, idx: &[usize]) {
        let (q, a, b) = (self.q, self.a, self.b);
        for (k, &i) in idx.iter().enumerate() {
            (self.q[k], self.a[k], self.b[k]) = (q[i], a[i], b[i]);
        }
    }
}

/// `V3ScaleAdd(a, t, b)`: `a·t + b`.
fn scale_add(a: Vec3, t: f32, b: Vec3) -> Vec3 {
    scale(a, t) + b
}

/// `closestPtPointSegment`.
fn segment(s: &mut Simplex) -> Vec3 {
    let (a, b) = (s.q[0], s.q[1]);
    let ab = b - a;
    let denom = dot(ab, ab);
    let nom = dot(neg(a), ab);
    if f32::EPSILON >= denom {
        s.size = 1;
        return a;
    }
    // FClamp = FMax(FMin(..)): clamp() would keep a NaN
    #[allow(clippy::manual_clamp)]
    let t = (nom / denom).min(1.0).max(0.0);
    scale_add(ab, t, a)
}

/// `FSel(|x| > eps, 1/x, 0)`.
fn recip_or_zero(x: f32) -> f32 {
    if x.abs() > f32::EPSILON { 1.0 / x } else { 0.0 }
}

/// `closestPtPointTriangleBaryCentric`: `(squared distance, point)`; `idx`/`size` name the feature.
fn triangle_bary(a: Vec3, b: Vec3, c: Vec3, idx: &mut [usize; 3], size: &mut usize) -> (f32, Vec3) {
    *size = 3;
    let (ab, ac) = (b - a, c - a);
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if nn == 0.0 {
        return (f32::MAX, Vec3::ZERO);
    }
    let va = dot(n, cross(b, c));
    let vb = dot(n, cross(c, a));
    let vc = dot(n, cross(a, b));
    if va >= 0.0 && vb >= 0.0 && vc >= 0.0 {
        let q = scale(n, dot(n, a) / nn);
        return (dot(q, q), q);
    }
    let (ap, bp, cp) = (neg(a), neg(b), neg(c));
    let (d1, d2, d3) = (dot(ab, ap), dot(ac, ap), dot(ab, bp));
    let (d4, d5, d6) = (dot(ac, bp), dot(ab, cp), dot(ac, cp));
    let (unom, udenom) = (d4 - d3, d5 - d6);
    *size = 2;
    if 0.0 >= vc && d1 >= 0.0 && 0.0 >= d3 {
        let q = scale_add(ab, d1 * recip_or_zero(d1 - d3), a);
        return (dot(q, q), q);
    }
    if 0.0 >= va && d4 >= d3 && d5 >= d6 {
        let t = unom * recip_or_zero(unom + udenom);
        (idx[0], idx[1]) = (idx[1], idx[2]);
        let q = scale_add(c - b, t, b);
        return (dot(q, q), q);
    }
    if 0.0 >= vb && d2 >= 0.0 && 0.0 >= d6 {
        let q = scale_add(ac, d2 * recip_or_zero(d2 - d6), a);
        idx[1] = idx[2];
        return (dot(q, q), q);
    }
    *size = 1;
    if 0.0 >= d1 && 0.0 >= d2 {
        return (dot(a, a), a);
    }
    if d3 >= 0.0 && d3 >= d4 {
        idx[0] = idx[1];
        return (dot(b, b), b);
    }
    idx[0] = idx[2];
    (dot(c, c), c)
}

/// `closestPtPointTriangle`.
fn triangle(s: &mut Simplex) -> Vec3 {
    s.size = 3;
    let (a, b, c) = (s.q[0], s.q[1], s.q[2]);
    let area = cross(b - a, c - a);
    if f32::EPSILON >= dot(area, area) {
        s.size = 2;
        return segment(s);
    }
    let (mut idx, mut size) = ([0, 1, 2], 3);
    let (_, p) = triangle_bary(a, b, c, &mut idx, &mut size);
    if size != 3 {
        s.keep(&idx[..2]);
        s.size = size;
    }
    p
}

/// `PointOutsideOfPlane4`: for faces abc, acd, adb, bdc, whether the origin is on the far side.
fn outside4(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> [bool; 4] {
    let (ab, ac, ad, bd, bc) = (b - a, c - a, d - a, d - b, c - b);
    let (v0, v1, v2, v3) = (cross(ab, ac), cross(ac, ad), cross(ad, ab), cross(bd, bc));
    let sa = [dot(v0, a), dot(v1, a), dot(v2, a), dot(v3, a)];
    let sd = [dot(v0, d), dot(v1, b), dot(v2, c), dot(v3, b)];
    std::array::from_fn(|k| sa[k] * sd[k] >= -1e-6)
}

/// `closestPtPointTetrahedron`.
fn tetrahedron(s: &mut Simplex) -> Vec3 {
    let (a, b, c, d) = (s.q[0], s.q[1], s.q[2], s.q[3]);
    let n = normalize(cross(b - a, c - a));
    if 1e-4 > dot(n, d - a).abs() {
        s.size = 3;
        return triangle(s);
    }
    let out = outside4(a, b, c, d);
    if out == [false; 4] {
        return Vec3::ZERO;
    }
    // getClosestPtPointTriangle: the nearest of the faces the origin is outside of.
    let faces = [[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]];
    let (mut best, mut closest, mut idx) = (f32::MAX, Vec3::ZERO, [0, 1, 2]);
    for (k, f) in faces.iter().enumerate().filter(|(k, _)| out[*k]) {
        let (mut fi, mut size) = (*f, 3);
        let (d2, p) = triangle_bary(s.q[f[0]], s.q[f[1]], s.q[f[2]], &mut fi, &mut size);
        // the first face writes through unconditionally; later ones only when strictly nearer
        if k == 0 || best > d2 {
            (best, closest, idx, s.size) = (d2, p, fi, size);
        }
    }
    s.keep(&idx);
    closest
}

/// `GJKCPairDoSimplex`.
pub(crate) fn do_simplex(s: &mut Simplex, support: Vec3) -> Vec3 {
    match s.size {
        1 => support,
        2 => segment(s),
        3 => triangle(s),
        _ => tetrahedron(s),
    }
}

/// `barycentricCoordinates(p, a, b)`.
fn bary2(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let (v0, v1) = (a - p, b - p);
    let d = v1 - v0;
    let den = dot(d, d);
    let num = dot(neg(v0), d);
    num * if den > 0.0 { 1.0 / den } else { 0.0 }
}

/// `barycentricCoordinates(p, a, b, c)`.
fn bary3(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (f32, f32) {
    let n = cross(b - a, c - a);
    let (pa, pb, pc) = (a - p, b - p, c - p);
    let va = dot(n, cross(pb, pc));
    let vb = dot(n, cross(pc, pa));
    let vc = dot(n, cross(pa, pb));
    let total = va + (vb + vc);
    let den = if total == 0.0 { 0.0 } else { 1.0 / total };
    (vb * den, vc * den)
}

/// `getClosestPoint`: the points on A and B behind `closest`.
pub(crate) fn closest_point(s: &Simplex, closest: Vec3) -> (Vec3, Vec3) {
    let (q, a, b) = (&s.q, &s.a, &s.b);
    match s.size {
        1 => (a[0], b[0]),
        2 => {
            let v = bary2(closest, q[0], q[1]);
            (scale_add(a[1] - a[0], v, a[0]), scale_add(b[1] - b[0], v, b[0]))
        }
        // a tetrahedron enclosing the origin: the switch has no case for it
        4 => (Vec3::ZERO, Vec3::ZERO),
        _ => {
            let (v, w) = bary3(closest, q[0], q[1], q[2]);
            let pa = a[0] + (scale(a[1] - a[0], v) + scale(a[2] - a[0], w));
            let pb = b[0] + (scale(b[1] - b[0], v) + scale(b[2] - b[0], w));
            (pa, pb)
        }
    }
}

//! PhysX 4.1's GJK over its own support shapes, in the frame of shape B: `gjkRaycast` (gjk/GuGJKRaycast.h) and `gjk`
//! (gjk/GuGJK.h). SSE2 arithmetic (`aos`).

use super::aos::{dot, neg, normalize, normalize_safe, scale};
use super::simplex::{Simplex, closest_point, do_simplex};
use crate::math::{Vec3, v3};

/// `ConvexV`'s margins; `round`: the margin is the shape's radius, its support that of the core.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Margins {
    pub margin: f32,
    pub min: f32,
    pub sweep: f32,
    pub round: bool,
}

pub(crate) trait PxSupport {
    fn support(&self, d: Vec3) -> Vec3;
    fn margins(&self) -> Margins;
}

/// `CapsuleV`; a sphere has both ends at its centre.
pub(crate) struct CapsuleV {
    pub p0: Vec3,
    pub p1: Vec3,
    pub radius: f32,
}

impl PxSupport for CapsuleV {
    fn support(&self, d: Vec3) -> Vec3 {
        if dot(self.p0, d) > dot(self.p1, d) { self.p0 } else { self.p1 }
    }

    fn margins(&self) -> Margins {
        Margins { margin: self.radius, min: self.radius, sweep: 0.0, round: true }
    }
}

/// `V3ExtractMin`.
pub(crate) fn least(v: Vec3) -> f32 {
    v.x.min(v.y).min(v.z)
}

/// `M33MulV3`.
pub(crate) fn mul(m: &[Vec3; 3], v: Vec3) -> Vec3 {
    scale(m[0], v.x) + scale(m[1], v.y) + scale(m[2], v.z)
}

/// `BoxV` at the origin of B's frame.
pub(crate) struct BoxV(pub Vec3);

impl PxSupport for BoxV {
    /// `dir > 0 ? e : −e` per component.
    fn support(&self, d: Vec3) -> Vec3 {
        let s = |d: f32, e: f32| if d > 0.0 { e } else { 0.0 - e };
        v3(s(d.x, self.0.x), s(d.y, self.0.y), s(d.z, self.0.z))
    }

    fn margins(&self) -> Margins {
        let e = least(self.0);
        Margins { margin: e * 0.15, min: e * 0.05, sweep: e * 0.05, round: false }
    }
}

/// `RelativeConvex<BoxV>`: the box at `p`, `rot`'s columns its axes.
pub(crate) struct RelativeBox {
    pub half: BoxV,
    pub p: Vec3,
    pub rot: [Vec3; 3],
}

impl PxSupport for RelativeBox {
    fn support(&self, d: Vec3) -> Vec3 {
        let [a, b, c] = self.rot;
        let back = [v3(a.x, b.x, c.x), v3(a.y, b.y, c.y), v3(a.z, b.z, c.z)];
        self.p + mul(&self.rot, self.half.support(mul(&back, d)))
    }

    fn margins(&self) -> Margins {
        self.half.margins()
    }
}

/// `gjkRaycast`: A still, B from the origin along `r`: `(lambda, normal, closest point on A)`. `inflation` holds A's radius.
pub(crate) fn raycast(a: &impl PxSupport, b: &impl PxSupport, initial: Vec3, r: Vec3, inflation: f32) -> Option<(f32, Vec3, Vec3)> {
    let init = if dot(initial, initial) > f32::EPSILON { initial } else { v3(1.0, 0.0, 0.0) };
    let isd = normalize(init);
    let (a0, b0) = (a.support(neg(isd)), b.support(isd));
    let mut s = Simplex::new(a0 - b0, a0, b0);
    let mut lambda = 0.0f32;
    let mut x = Vec3::ZERO;
    let mut v = neg(s.q[0]);
    let eps1 = a.margins().sweep.min(b.margins().sweep) * 0.1;
    let ipe = eps1 + inflation;
    let (eps2, inflation2) = (eps1 * eps1, ipe * ipe);
    let mut clos = s.q[0];
    let mut pre_clos = clos;
    let mut s_dist = dot(v, v);
    let mut not_terminated = s_dist > eps2;
    let mut not_degenerated = true;
    let mut nor = v;
    // PhysX asserts size < 4 here: a full simplex ends the loop with sDist 0 first.
    while not_terminated && s.size < 4 {
        let mut min_dist = s_dist;
        pre_clos = clos;
        let vn = normalize(v);
        let nvn = neg(vn);
        let support_a = a.support(vn);
        let mut support_b = x + b.support(nvn);
        let mut support = support_a - support_b;
        let vw = dot(vn, neg(support)) - ipe;
        if vw > 0.0 {
            let vr = dot(vn, r);
            if vr >= 0.0 {
                return None;
            }
            let old = lambda;
            lambda -= vw / vr;
            if lambda > old {
                if lambda > 1.0 {
                    return None;
                }
                let pre = x;
                x = scale(r, lambda) + Vec3::ZERO;
                s.shift(x - pre);
                support_b = x + b.support(nvn);
                support = support_a - support_b;
                min_dist = f32::MAX;
                nor = v;
            }
        }
        s.push(support, support_a, support_b);
        clos = do_simplex(&mut s, support);
        v = neg(clos);
        s_dist = dot(clos, clos);
        not_degenerated = min_dist > s_dist;
        not_terminated = s_dist > inflation2 && not_degenerated;
    }
    if !(s_dist > eps2 && not_degenerated) {
        v = nor;
    }
    let nor = neg(normalize_safe(v, Vec3::ZERO));
    let closest = if not_degenerated { clos } else { pre_clos };
    let (on_a, _) = closest_point(&s, closest);
    let m = a.margins();
    Some((lambda, nor, if m.round { on_a - scale(nor, m.margin) } else { on_a }))
}

/// `GjkStatus`; `Close` with the closest point on B.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Gjk {
    Apart,
    Close(Vec3),
    Contact,
}

/// `gjk` for a B that is not round; shapes further apart than `contact_dist` are `Apart`.
pub(crate) fn gjk(a: &impl PxSupport, b: &impl PxSupport, initial: Vec3, contact_dist: f32) -> Gjk {
    let (ma, mb) = (a.margins(), b.margins());
    let mut s = Simplex::new(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
    s.size = 0;
    let mut closest = if dot(initial, initial) > 0.0 { initial } else { v3(1.0, 0.0, 0.0) };
    let mut v = normalize(closest);
    let eps = (ma.min.min(mb.min) * 0.1).max(1e-6);
    let sum = if ma.round { ma.margin } else { 0.0 };
    let separating = sum + contact_dist;
    let rel_dif = 1.0 - 0.000225f32;
    let mut dist = f32::MAX;
    loop {
        let (prev_dist, prev_closest) = (dist, closest);
        let (on_a, on_b) = (a.support(neg(closest)), b.support(closest));
        let support = on_a - on_b;
        let sign_dist = dot(v, support);
        if sign_dist > separating {
            return Gjk::Apart;
        }
        if sign_dist > sum && sign_dist > rel_dif * dist {
            return Gjk::Close(closest_point(&s, closest).1);
        }
        s.push(support, on_a, on_b);
        closest = do_simplex(&mut s, support);
        dist = dot(closest, closest).sqrt();
        v = v3(closest.x / dist, closest.y / dist, closest.z / dist);
        let not_degenerated = prev_dist > dist;
        if dist > eps && not_degenerated && s.size < 4 {
            continue;
        }
        if not_degenerated {
            return Gjk::Contact;
        }
        let acceptance = if sum > 0.0 { sum } else { ma.margin.min(mb.margin) * 0.2 };
        let on_b = closest_point(&s, prev_closest).1;
        return if (prev_dist - sum).max(0.0) > acceptance { Gjk::Close(on_b) } else { Gjk::Contact };
    }
}

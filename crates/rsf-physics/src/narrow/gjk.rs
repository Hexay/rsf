//! Generic GJK distance between convex support shapes (f32, not bit-exact) — the narrowphase for
//! overlaps and sweeps. Vanilla's own `GJK.Distance2` port is `vanilla::gjk`.

use crate::math::{Quat, Vec3};

pub(crate) trait Support {
    fn support(&self, d: Vec3) -> Vec3;
    fn any_point(&self) -> Vec3;
}

impl Support for Vec3 {
    fn support(&self, _: Vec3) -> Vec3 {
        *self
    }
    fn any_point(&self) -> Vec3 {
        *self
    }
}

impl<const N: usize> Support for [Vec3; N] {
    fn support(&self, d: Vec3) -> Vec3 {
        let mut best = self[0];
        let mut best_dot = best.dot(d);
        for &p in &self[1..] {
            let k = p.dot(d);
            if k > best_dot {
                (best, best_dot) = (p, k);
            }
        }
        best
    }
    fn any_point(&self) -> Vec3 {
        self[0]
    }
}

/// An oriented box in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obb {
    pub center: Vec3,
    pub rotation: Quat,
    pub half: Vec3,
}

const AXES: [Vec3; 3] = [
    Vec3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    },
    Vec3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    },
    Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    },
];

impl Obb {
    pub fn axes(&self) -> [Vec3; 3] {
        AXES.map(|a| self.rotation.rotate(a))
    }
}

impl Support for Obb {
    fn support(&self, d: Vec3) -> Vec3 {
        let [ax, ay, az] = self.axes();
        let pick = |axis: Vec3, h: f32| {
            if axis.dot(d) >= 0.0 {
                axis * h
            } else {
                axis * -h
            }
        };
        self.center + pick(ax, self.half.x) + pick(ay, self.half.y) + pick(az, self.half.z)
    }
    fn any_point(&self) -> Vec3 {
        self.center
    }
}

/// Closest points between two convex cores: `(distance, on_a, on_b)`; distance 0 when they overlap.
pub(crate) fn distance(
    a: &(impl Support + ?Sized),
    b: &(impl Support + ?Sized),
) -> (f32, Vec3, Vec3) {
    let (pa, pb) = (a.any_point(), b.any_point());
    let mut simplex = Simplex::of(&[(pa - pb, pa, pb)]);
    let mut closest = (pa - pb, pa, pb);
    for _ in 0..64 {
        let (v, on_a, on_b, reduced) = closest_on_simplex(simplex.verts());
        simplex = reduced;
        closest = (v, on_a, on_b);
        let vv = v.length_squared();
        if vv < 1e-14 || simplex.len == 4 {
            return (0.0, on_a, on_b);
        }
        let sa = a.support(-v);
        let sb = b.support(v);
        let w = sa - sb;
        if vv - v.dot(w) <= vv * 1e-6 + 1e-12 || simplex.verts().iter().any(|s| s.0 == w) {
            break;
        }
        simplex.push((w, sa, sb));
    }
    let (v, on_a, on_b) = closest;
    (v.length(), on_a, on_b)
}

/// A simplex vertex: (Minkowski point, a point, b point).
type Vert = (Vec3, Vec3, Vec3);
/// Nearest point, its points on A and B, and the reduced simplex.
type Closest = (Vec3, Vec3, Vec3, Simplex);

#[derive(Clone, Copy)]
struct Simplex {
    v: [Vert; 4],
    len: usize,
}

impl Simplex {
    fn of(verts: &[Vert]) -> Simplex {
        let mut s = Simplex { v: [(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO); 4], len: 0 };
        for &x in verts {
            s.push(x);
        }
        s
    }

    fn push(&mut self, x: Vert) {
        self.v[self.len] = x;
        self.len += 1;
    }

    fn verts(&self) -> &[Vert] {
        &self.v[..self.len]
    }
}

/// The point of the simplex nearest the origin, the matching points on A and B, and the smallest
/// sub-simplex that still contains it.
fn closest_on_simplex(s: &[Vert]) -> Closest {
    match s.len() {
        1 => (s[0].0, s[0].1, s[0].2, Simplex::of(s)),
        2 => segment(s[0], s[1]),
        3 => triangle(s[0], s[1], s[2]),
        _ => tetrahedron(s),
    }
}

fn blend(parts: &[(Vert, f32)]) -> (Vec3, Vec3, Vec3) {
    parts
        .iter()
        .fold((Vec3::ZERO, Vec3::ZERO, Vec3::ZERO), |(v, a, b), (p, w)| {
            (v + p.0 * *w, a + p.1 * *w, b + p.2 * *w)
        })
}

fn segment(a: Vert, b: Vert) -> Closest {
    let ab = b.0 - a.0;
    let t = -a.0.dot(ab);
    if t <= 0.0 {
        return (a.0, a.1, a.2, Simplex::of(&[a]));
    }
    let len = ab.length_squared();
    if t >= len {
        return (b.0, b.1, b.2, Simplex::of(&[b]));
    }
    let t = t / len;
    let (v, pa, pb) = blend(&[(a, 1.0 - t), (b, t)]);
    (v, pa, pb, Simplex::of(&[a, b]))
}

/// Ericson's `ClosestPtPointTriangle` with the query point at the origin.
fn triangle(a: Vert, b: Vert, c: Vert) -> Closest {
    let (pa, pb, pc) = (a.0, b.0, c.0);
    let (ab, ac, ap) = (pb - pa, pc - pa, -pa);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (pa, a.1, a.2, Simplex::of(&[a]));
    }
    let bp = -pb;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (pb, b.1, b.2, Simplex::of(&[b]));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return segment(a, b);
    }
    let cp = -pc;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (pc, c.1, c.2, Simplex::of(&[c]));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return segment(a, c);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return segment(b, c);
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    let (p, qa, qb) = blend(&[(a, 1.0 - v - w), (b, v), (c, w)]);
    (p, qa, qb, Simplex::of(&[a, b, c]))
}

fn tetrahedron(s: &[Vert]) -> Closest {
    let faces = [[0, 1, 2, 3], [0, 1, 3, 2], [0, 2, 3, 1], [1, 2, 3, 0]];
    let mut best: Option<(f32, Closest)> = None;
    let mut inside = true;
    for [i, j, k, opposite] in faces {
        let (a, b, c, d) = (s[i].0, s[j].0, s[k].0, s[opposite].0);
        let n = (b - a).cross(c - a);
        let origin_side = (-a).dot(n);
        let other_side = (d - a).dot(n);
        // Origin and the fourth vertex on opposite sides (or a flat tetrahedron): outside through this face.
        if other_side == 0.0 || origin_side * other_side < 0.0 {
            inside = false;
            let candidate = triangle(s[i], s[j], s[k]);
            let dist = candidate.0.length_squared();
            if best.as_ref().is_none_or(|(d, _)| dist < *d) {
                best = Some((dist, candidate));
            }
        }
    }
    match best {
        Some((_, found)) if !inside => found,
        _ => {
            let (v, a, b) = blend(&[(s[0], 0.25), (s[1], 0.25), (s[2], 0.25), (s[3], 0.25)]);
            (v * 0.0, a, b, Simplex::of(s))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    fn unit_box(center: Vec3) -> Obb {
        Obb {
            center,
            rotation: Quat::IDENTITY,
            half: Vec3::ONE,
        }
    }

    #[test]
    fn box_box_face_gap_is_exact() {
        let (d, ..) = distance(&unit_box(Vec3::ZERO), &unit_box(v3(5.0, 0.0, 0.0)));
        assert!((d - 3.0).abs() < 1e-5, "{d}");
    }

    #[test]
    fn point_to_triangle_interior_and_edge() {
        let tri = [v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 4.0), v3(4.0, 0.0, 0.0)];
        let (d, _, on) = distance(&v3(1.0, 2.0, 1.0), &tri);
        assert!((d - 2.0).abs() < 1e-5 && (on - v3(1.0, 0.0, 1.0)).length() < 1e-5);
        let (d, ..) = distance(&v3(-3.0, 0.0, 1.0), &tri);
        assert!((d - 3.0).abs() < 1e-5, "{d}");
    }

    #[test]
    fn overlapping_boxes_and_a_point_inside_are_zero() {
        assert_eq!(
            distance(&unit_box(Vec3::ZERO), &unit_box(v3(1.5, 0.5, 0.0))).0,
            0.0
        );
        assert_eq!(distance(&v3(0.2, 0.3, -0.4), &unit_box(Vec3::ZERO)).0, 0.0);
    }

    #[test]
    fn segment_to_rotated_box() {
        let b = Obb {
            center: Vec3::ZERO,
            rotation: crate::math::unity::euler(0.0, 45.0, 0.0),
            half: Vec3::ONE,
        };
        let seg = [v3(3.0, -5.0, 0.0), v3(3.0, 5.0, 0.0)];
        let (d, ..) = distance(&seg, &b);
        assert!((d - (3.0 - std::f32::consts::SQRT_2)).abs() < 1e-4, "{d}");
    }
}

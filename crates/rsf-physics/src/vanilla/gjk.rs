//! `GJK.Distance2` — a Burst direct call, so f32 throughout with no FMA. Copied verbatim in
//! structure: the nineteen sign tests of the tetrahedron case are what the game runs.

use super::Obb;
use crate::math::{Vec3, v3};

const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// Which path an input took, for blaming a miss on arithmetic or on a flipped branch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Walk {
    pub iterations: u32,
    pub size: u32,
    pub enclosed: bool,
}

/// The squared distance between two boxes, `0` if they overlap or touch.
pub fn distance2(a: &Obb, b: &Obb) -> f32 {
    walk(a, b).0
}

pub fn walk(a: &Obb, b: &Obb) -> (f32, Walk) {
    let (av, bv) = (a.corners(), b.corners());
    let d0 = support(&av, UP) - support(&bv, -UP);
    let mut s = Simplex {
        a: d0,
        size: 1,
        direction: d0,
        scaled_distance: d0.dot(d0),
        ..Default::default()
    };
    let mut num = s.scaled_distance;
    let mut path = Walk::default();
    for _ in 0..32 {
        let w = support(&av, -s.direction) - support(&bv, s.direction);
        let num2 = (s.a - w).dot(s.direction);
        // As the C# has it: a NaN fails the `<` and keeps iterating.
        if num2 * num2.abs() < 1E-08 * num {
            break;
        }
        path.iterations += 1;
        match s.size {
            1 => s.b = w,
            2 => s.c = w,
            _ => s.d = w,
        }
        s.size += 1;
        s.solve();
        num = s.direction.dot(s.direction);
        if s.size == 4 {
            s.scaled_distance = 0.0;
            path.enclosed = true;
            break;
        }
    }
    path.size = s.size;
    if num == 0.0 {
        return (0.0, path);
    }
    // `(s*s)/num`, two roundings in that order.
    ((s.scaled_distance * s.scaled_distance) / num, path)
}

/// Strict `>` from `float.MinValue`: ties keep the earlier corner, a NaN keeps the incumbent.
fn support(vertices: &[Vec3; 8], direction: Vec3) -> Vec3 {
    let mut best = f32::MIN;
    let mut result = Vec3::ZERO;
    for &v in vertices {
        let p = v.dot(direction);
        if p > best {
            (best, result) = (p, v);
        }
    }
    result
}

fn det(a: Vec3, b: Vec3, c: Vec3) -> f32 {
    a.cross(b).dot(c)
}

#[derive(Clone, Copy, Debug, Default)]
struct Simplex {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
    size: u32,
    direction: Vec3,
    scaled_distance: f32,
}

impl Simplex {
    fn point(&mut self) {
        self.direction = self.a;
        self.scaled_distance = self.direction.dot(self.direction);
    }

    fn line(&mut self) {
        let v = self.b - self.a;
        let num = v.dot(v);
        if (-self.a).dot(v) >= num {
            self.size = 1;
            self.a = self.b;
            self.point();
        } else {
            self.direction = v.cross(self.a).cross(v);
            self.scaled_distance = self.direction.dot(self.a);
        }
    }

    fn triangle(&mut self) {
        let (rhs, lhs) = (self.a - self.c, self.b - self.c);
        let mut n = lhs.cross(rhs);
        let (e1, e2) = (lhs.cross(n), n.cross(rhs));
        let (num, num2) = (e1.dot(self.b), e2.dot(self.c));
        if num < 0.0 {
            if num2 >= 0.0 || det(n, e1, self.c) < 0.0 {
                self.a = self.b;
            }
        } else if num2 >= 0.0 {
            let mut num3 = self.c.dot(n);
            if num3 < 0.0 {
                std::mem::swap(&mut self.a, &mut self.b);
                n = -n;
                num3 = 0.0 - num3;
            }
            self.direction = n;
            self.scaled_distance = num3;
            return;
        }
        self.b = self.c;
        self.size = 2;
        self.line();
    }

    /// The else path's three cases perform the same relabel, and the enclosure early-out leaves
    /// `size` at 4 — both as the game does (rust-seed-reversal docs/spec/GJK-SPEC.md).
    fn tetrahedron(&mut self) {
        let lhs = self.a.cross(self.b);
        let lhs2 = self.b.cross(self.c);
        let lhs3 = self.c.cross(self.a);
        let v = v3(lhs.dot(self.d), lhs2.dot(self.d), lhs3.dot(self.d));
        if v.x >= -1E-05 && v.y >= -1E-05 && v.z >= -1E-05 {
            self.direction = Vec3::ZERO;
            return;
        }
        let flag = lhs.dot(self.d) >= 0.0;
        let flag2 = lhs2.dot(self.d) >= 0.0;
        let flag3 = lhs3.dot(self.d) >= 0.0;
        let (v2, v3_, v4) = (self.d - self.a, self.d - self.b, self.d - self.c);
        let (v5, v6, v7) = (v2.cross(v3_), v3_.cross(v4), v4.cross(v2));
        let flag4 = det(v5, v2, self.d) >= 0.0;
        let flag5 = det(v6, v3_, self.d) >= 0.0;
        let flag6 = det(v7, v4, self.d) >= 0.0;
        let flag7 = det(v3_, v5, self.d) >= 0.0;
        let flag8 = det(v4, v6, self.d) >= 0.0;
        let flag9 = det(v2, v7, self.d) >= 0.0;
        let num = flag4 && flag7 && !flag;
        let flag10 = flag5 && flag8 && !flag2;
        let flag11 = flag6 && flag9 && !flag3;
        if num || flag10 || flag11 {
            if flag10 {
                self.a = self.b;
                self.b = self.c;
            } else if flag11 {
                self.b = self.c;
            }
        } else {
            let flag12 = v2.dot(self.d) >= 0.0;
            let flag13 = v3_.dot(self.d) >= 0.0;
            let flag14 = v4.dot(self.d) >= 0.0;
            if (!flag4 && !flag9 && flag12)
                || (!flag5 && !flag7 && flag13)
                || (!flag6 && !flag8 && flag14)
            {
                self.a = self.b;
                self.b = self.c;
            }
        }
        self.c = self.d;
        self.size = 3;
        self.triangle();
    }

    fn solve(&mut self) {
        match self.size {
            1 => self.point(),
            2 => self.line(),
            3 => self.triangle(),
            _ => self.tetrahedron(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Quat;
    use crate::vanilla::Bounds;

    fn axis_box(position: Vec3, extents: Vec3) -> Obb {
        Obb::new(
            position,
            Vec3::ONE,
            Quat::IDENTITY,
            Bounds {
                center: Vec3::ZERO,
                extents,
            },
        )
    }

    #[test]
    fn separated_axis_aligned_boxes_give_the_analytic_gap() {
        let a = axis_box(v3(0.0, 0.0, 0.0), v3(2.0, 2.0, 2.0));
        let b = axis_box(v3(7.0, 0.0, 0.0), v3(2.0, 2.0, 2.0));
        assert_eq!(distance2(&a, &b), 9.0);
        assert_eq!(distance2(&b, &a), 9.0);
        assert_eq!(
            distance2(&a, &axis_box(v3(7.0, 8.0, 0.0), v3(2.0, 2.0, 2.0))),
            25.0
        );
    }

    #[test]
    fn overlapping_and_touching_boxes_are_zero() {
        let a = axis_box(Vec3::ZERO, v3(2.0, 2.0, 2.0));
        assert_eq!(
            distance2(&a, &axis_box(v3(1.0, 0.0, 0.0), v3(2.0, 2.0, 2.0))),
            0.0
        );
        assert_eq!(
            distance2(&a, &axis_box(v3(4.0, 0.0, 0.0), v3(2.0, 2.0, 2.0))),
            0.0
        );
        let (_, overlapping) = walk(&a, &axis_box(v3(1.0, 1.0, 1.0), v3(2.0, 2.0, 2.0)));
        assert!(overlapping.enclosed && overlapping.size == 4);
    }

    #[test]
    fn support_ties_keep_the_earlier_vertex() {
        let unit = axis_box(Vec3::ZERO, Vec3::ONE);
        assert_eq!(
            support(&unit.corners(), v3(1.0, 0.0, 0.0)),
            v3(1.0, 1.0, 1.0)
        );
        assert_eq!(support(&unit.corners(), Vec3::ZERO), v3(1.0, 1.0, 1.0));
    }
}

//! `Gu::OBBAABBTest` (GuBVHTestsSIMD.h): an oriented box against a node's box, all 15 axes, as SSE sums them.

use crate::math::{Vec3, v3};
use crate::narrow::aos;

pub(crate) struct ObbTest {
    center: Vec3,
    half: Vec3,
    /// `mRT`, the transposed rotation's columns, and `mART`, their padded absolutes.
    rt: [Vec3; 3],
    art: [Vec3; 3],
    /// `mBB_xyz`; `mBB_123`, `mBB_456`, `mBB_789`.
    along: Vec3,
    edges: [Vec3; 3],
}

fn each(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x * b.x, a.y * b.y, a.z * b.z)
}

fn yzx(a: Vec3) -> Vec3 {
    v3(a.y, a.z, a.x)
}

fn zxy(a: Vec3) -> Vec3 {
    v3(a.z, a.x, a.y)
}

/// `V3OutOfBounds`.
fn outside(a: Vec3, max: Vec3) -> bool {
    a.x.abs() > max.x || a.y.abs() > max.y || a.z.abs() > max.z
}

impl ObbTest {
    /// `rotation`: the box's axes; `half`: already grown.
    pub(crate) fn new(center: Vec3, rotation: [Vec3; 3], half: Vec3) -> ObbTest {
        let [x, y, z] = rotation;
        let rt = [v3(x.x, y.x, z.x), v3(x.y, y.y, z.y), v3(x.z, y.z, z.z)];
        let art = rt.map(|c| c.abs() + v3(1e-6, 1e-6, 1e-6));
        let along = v3(aos::dot(art[0], half), aos::dot(art[1], half), aos::dot(art[2], half));
        let edges = art.map(|a| each(yzx(half), zxy(a)) + each(zxy(half), yzx(a)));
        ObbTest { center, half, rt, art, along, edges }
    }

    /// The node's box as its centre and half extents.
    pub(crate) fn meets(&self, center: Vec3, e: Vec3) -> bool {
        let t = self.center - center;
        if outside(t, e + self.along) {
            return false;
        }
        let ([x, y, z], [ax, ay, az]) = (self.rt, self.art);
        if outside(z * t.z + (y * t.y + x * t.x), az * e.z + (ay * e.y + (ax * e.x + self.half))) {
            return false;
        }
        let [a, b, c] = self.edges;
        !(outside(y * t.z - z * t.y, ay * e.z + (az * e.y + a))
            || outside(z * t.x - x * t.z, ax * e.z + (az * e.x + b))
            || outside(x * t.y - y * t.x, ax * e.y + (ay * e.x + c)))
    }
}

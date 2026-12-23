//! `BV4_OverlapBoxCB`'s culling: which nodes and triangles of a scaled mesh an axis-aligned world box reaches, tested in
//! vertex space. Term order is PhysX 4.1's throughout; `V4Dot3` sums x, y, z in that order.

use crate::math::physx::{mat33_from_quat, quat_normalized_seq, rotate_inv};
use crate::math::{Quat, Vec3, quat, v3};
use crate::narrow::aos;

const EPSILON: f32 = 1e-6;

/// `OBBParams`: the box as an OBB in vertex space.
pub(super) struct BoxCull {
    center: [f32; 3],
    extents: [f32; 3],
    /// The box's axes, normalised.
    rot: [[f32; 3]; 3],
    /// `absRot`: the axes' absolute components plus [`EPSILON`].
    abs_rot: [[f32; 3]; 3],
    /// `mBB_PaddedAligned`: the OBB's half-size on the vertex-space axes.
    bounds: [f32; 3],
    /// `mTModelToBox_Padded`.
    to_box: [f32; 3],
}

fn arr(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// `PxMat33::transform`.
fn mul(m: [Vec3; 3], v: Vec3) -> Vec3 {
    m[0] * v.x + m[1] * v.y + m[2] * v.z
}

/// `V4PermYZXW`.
fn yzx([x, y, z]: [f32; 3]) -> [f32; 3] {
    [y, z, x]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn any_greater(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).any(|i| a[i] > b[i])
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Per lane the least and greatest of three vectors, as `_mm_min_ps`/`_mm_max_ps` chain them.
fn min_max(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (std::array::from_fn(|i| a[i].min(b[i]).min(c[i])), std::array::from_fn(|i| a[i].max(b[i]).max(c[i])))
}

/// `PxVec3::normalize`.
fn normalize(v: &mut Vec3) -> f32 {
    let m = v.length_squared().sqrt();
    if m > 0.0 {
        *v = *v * (1.0 / m);
    }
    m
}

/// `Ps::optimizeBoundingBox`: the skewed box axes made orthonormal, longest first; returns the half-sizes.
fn optimize_bounding_box(basis: &mut [Vec3; 3]) -> [f32; 3] {
    let mut magnitude = basis.map(|v| v.length_squared());
    let mut i = usize::from(magnitude[1] > magnitude[0]);
    let mut j = if magnitude[2] > magnitude[1 - i] { 2 } else { 1 - i };
    let k = 3 - i - j;
    if magnitude[i] < magnitude[j] {
        std::mem::swap(&mut i, &mut j);
    }
    let inv_sqrt = 1.0 / magnitude[i].sqrt();
    magnitude[i] *= inv_sqrt;
    basis[i] = basis[i] * inv_sqrt;
    let (dot_ij, dot_ik) = (basis[i].dot(basis[j]), basis[i].dot(basis[k]));
    magnitude[i] += dot_ij.abs() + dot_ik.abs();
    basis[j] = basis[j] - basis[i] * dot_ij;
    basis[k] = basis[k] - basis[i] * dot_ik;
    magnitude[j] = normalize(&mut basis[j]);
    let dot_jk = basis[j].dot(basis[k]);
    magnitude[j] += dot_jk.abs();
    basis[k] = basis[k] - basis[j] * dot_jk;
    magnitude[k] = normalize(&mut basis[k]);
    magnitude
}

impl BoxCull {
    /// `computeVertexSpaceOBB` of the world box `center` ± `half`, then `setupBoxParams`.
    pub fn new(center: Vec3, half: f32, position: Vec3, rotation: Quat, scale: Vec3) -> BoxCull {
        let q = quat_normalized_seq(rotation);
        let inverse = mat33_from_quat(quat(-q.x, -q.y, -q.z, q.w));
        let scale_inv = [v3(1.0 / scale.x, 0.0, 0.0), v3(0.0, 1.0 / scale.y, 0.0), v3(0.0, 0.0, 1.0 / scale.z)];
        let m = inverse.map(|c| mul(scale_inv, c));
        let p = mul(scale_inv, rotate_inv(q, v3(-position.x, -position.y, -position.z)));
        let mut basis = [v3(half, 0.0, 0.0), v3(0.0, half, 0.0), v3(0.0, 0.0, half)].map(|axis| mul(m, axis));
        let center = arr(mul(m, center) + p);
        let extents = optimize_bounding_box(&mut basis);
        let rot = basis.map(arr);
        let abs_rot = rot.map(|c| c.map(|v| EPSILON + v.abs()));
        BoxCull {
            center,
            extents,
            rot,
            abs_rot,
            bounds: std::array::from_fn(|a| extents[0] * abs_rot[0][a] + extents[1] * abs_rot[1][a] + extents[2] * abs_rot[2][a]),
            to_box: rot.map(|c| -dot3(center, c)),
        }
    }

    /// `BV4_BoxBoxOverlap` on a node's doubled centre and extents (`OPC_SLABS_GET_CEQ` halves them).
    pub fn meets_node(&self, c2: [f32; 3], e2: [f32; 3]) -> bool {
        let e = e2.map(|v| v * 0.5);
        let t: [f32; 3] = std::array::from_fn(|a| self.center[a] - c2[a] * 0.5);
        if (0..3).any(|a| t[a].abs() > e[a] + self.bounds[a]) {
            return false;
        }
        (0..3).all(|a| {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            let along = t[a] * self.rot[a][a] + t[b] * self.rot[a][b] + t[c] * self.rot[a][c];
            let reach = e[a] * self.abs_rot[a][a] + e[b] * self.abs_rot[a][b] + e[c] * self.abs_rot[a][c] + self.extents[a];
            along.abs() <= reach
        })
    }

    /// `intersectTriangleBoxBV4`: the triangle in the OBB's space against its half-sizes.
    pub fn meets_triangle(&self, tri: [Vec3; 3]) -> bool {
        let [v0, v1, v2] = tri.map(|v| std::array::from_fn(|a| self.rot[a][0] * v.x + self.rot[a][1] * v.y + self.rot[a][2] * v.z + self.to_box[a]));
        let e = self.extents;
        if (0..3).all(|a| e[a] >= f32::abs(v0[a])) {
            return true;
        }
        let (min, max) = min_max(v0, v1, v2);
        if any_greater(min, e) || any_greater(e.map(|v| 0.0 - v), max) {
            return false;
        }
        let (e0, e1) = (sub(v1, v0), sub(v2, v1));
        let normal = arr(aos::cross(v3(e0[0], e0[1], e0[2]), v3(e1[0], e1[1], e1[2])));
        let d = dot3(normal, v0);
        let corner: [f32; 3] = std::array::from_fn(|a| e[a].copysign(normal[a]));
        if d > dot3(normal, corner) || dot3(normal, corner.map(|v| -v)) > d {
            return false;
        }
        [e0, e1, sub(v0, v2)].into_iter().all(|edge| edge_axes_meet(edge, v0, v1, v2, e))
    }
}

/// `testClassIIIAxes`: the three cross products of `edge` with the box axes.
fn edge_axes_meet(edge: [f32; 3], v0: [f32; 3], v1: [f32; 3], v2: [f32; 3], extents: [f32; 3]) -> bool {
    let edge_yzx = yzx(edge);
    let project = |v: [f32; 3]| -> [f32; 3] {
        let v_yzx = yzx(v);
        std::array::from_fn(|a| v[a] * edge_yzx[a] - v_yzx[a] * edge[a])
    };
    let (min, max) = min_max(project(v0), project(v1), project(v2));
    let (abs, abs_yzx, extents_yzx) = (edge.map(f32::abs), edge_yzx.map(f32::abs), yzx(extents));
    let radius: [f32; 3] = std::array::from_fn(|a| extents[a] * abs_yzx[a] + extents_yzx[a] * abs[a]);
    !any_greater(min, radius) && !any_greater(radius.map(|r| 0.0 - r), max)
}

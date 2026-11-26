//! A rigid body's automatic mass distribution as UnityPlayer.so (build 26139947) derives it from the shapes: Unity's
//! update (0x15c2aa0) over PhysX 4.1 `PxRigidBodyExt::setMassAndUpdateInertia` (0x1e6ea70 → 0x1e6e840:
//! computeMassAndInertia 0x1e6f1b0, computeMassAndDiagInertia 0x1e70fb0, PxDiagonalize). Transcribed from
//! ExtRigidBodyExt.cpp / ExtInertiaTensor.h / PsMathUtils.cpp in source order, scalar f32; checked against the
//! native code by `rsf-physics mass-check` (research/vehicles/car-sim.md § Push 6; the ill-conditioned branch:
//! `mass_aabb`, § Push 9).

use super::bounds::Geom;
use super::closest::Shape;
use crate::math::physx::{quat_mul, rotate, rotate_inv};
use crate::{Quat, Vec3, quat, v3};

/// Columns.
pub type Mat = [Vec3; 3];

/// A convex mesh's `getMassInformation` (mesh vfunc +0x68): unit-density mass, inertia about `com`, `com`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConvexMass {
    pub mass: f32,
    pub inertia: Mat,
    pub com: Vec3,
}

const SIMULATION_SHAPE: u8 = 1;
const TRIGGER_SHAPE: u8 = 4;

fn mat_vec(m: &Mat, v: Vec3) -> Vec3 {
    m[0] * v.x + m[1] * v.y + m[2] * v.z
}

fn mat_mul(a: &Mat, b: &Mat) -> Mat {
    [mat_vec(a, b[0]), mat_vec(a, b[1]), mat_vec(a, b[2])]
}

fn transpose(m: &Mat) -> Mat {
    [v3(m[0].x, m[1].x, m[2].x), v3(m[0].y, m[1].y, m[2].y), v3(m[0].z, m[1].z, m[2].z)]
}

fn scaled(m: &Mat, s: f32) -> Mat {
    [m[0] * s, m[1] * s, m[2] * s]
}

fn added(a: &Mat, b: &Mat) -> Mat {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn diagonal(d: Vec3) -> Mat {
    [v3(d.x, 0.0, 0.0), v3(0.0, d.y, 0.0), v3(0.0, 0.0, d.z)]
}

fn is_zero(v: Vec3) -> bool {
    v.x == 0.0 && v.y == 0.0 && v.z == 0.0
}

fn at(m: &Mat, col: usize, row: usize) -> f32 {
    let c = m[col];
    [c.x, c.y, c.z][row]
}

/// `PxMat33(const PxQuat&)`.
pub fn from_quat(q: Quat) -> Mat {
    let (x2, y2, z2) = (q.x + q.x, q.y + q.y, q.z + q.z);
    let (xx, yy, zz) = (x2 * q.x, y2 * q.y, z2 * q.z);
    let (xy, xz, xw) = (x2 * q.y, x2 * q.z, x2 * q.w);
    let (yz, yw, zw) = (y2 * q.z, y2 * q.w, z2 * q.w);
    [v3(1.0 - yy - zz, xy + zw, xz - yw), v3(xy - zw, 1.0 - xx - zz, yz + xw), v3(xz + yw, yz - xw, 1.0 - xx - yy)]
}

/// `Ext::InertiaTensorComputer`: inertia `i` about the actor origin's axes, centre of mass `g`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inertia {
    pub i: Mat,
    pub g: Vec3,
    pub mass: f32,
}

impl Inertia {
    pub const ZERO: Inertia = Inertia { i: [Vec3::ZERO; 3], g: Vec3::ZERO, mass: 0.0 };

    fn diagonal(mass: f32, d: Vec3) -> Self {
        Inertia { i: diagonal(d), g: Vec3::ZERO, mass }
    }

    fn sphere(r: f32) -> Self {
        let m = (4.0f32 / 3.0) * std::f32::consts::PI * r * r * r;
        let s = m * r * r * (2.0f32 / 5.0);
        Self::diagonal(m, v3(s, s, s))
    }

    pub(super) fn cuboid(h: Vec3) -> Self {
        let mut vol = 1.0f32;
        for e in [h.x, h.y, h.z] {
            if e != 0.0 {
                vol *= e;
            }
        }
        let mass = 8.0 * vol;
        let s = (1.0f32 / 3.0) * mass;
        let (x, y, z) = (h.x * h.x, h.y * h.y, h.z * h.z);
        Self::diagonal(mass, v3(y + z, z + x, x + y) * s)
    }

    /// `setCapsule(0, r, l)`: PhysX capsules lie along x.
    fn capsule(r: f32, l: f32) -> Self {
        let pi = std::f32::consts::PI;
        let m = (4.0f32 / 3.0) * pi * r * r * r + pi * r * r * (2.0 * l);
        let t = pi * r * r;
        let i1 = t * ((r * r * r * 8.0 / 15.0) + (l * r * r));
        let i2 = t * ((r * r * r * 8.0 / 15.0) + (l * r * r * 3.0 / 2.0) + (l * l * r * 4.0 / 3.0) + (l * l * l * 2.0 / 3.0));
        Self::diagonal(m, v3(i1, i2, i2))
    }

    fn rotate(&mut self, rot: &Mat) {
        self.i = mat_mul(&mat_mul(rot, &self.i), &transpose(rot));
        self.g = mat_vec(rot, self.g);
    }

    pub fn translate(&mut self, t: Vec3) {
        if is_zero(t) {
            return;
        }
        let skew = |g: Vec3| [v3(0.0, g.z, -g.y), v3(-g.z, 0.0, g.x), v3(g.y, -g.x, 0.0)];
        let t1 = skew(self.g);
        let sum = self.g + t;
        let t1t1 = mat_mul(&t1, &t1);
        let d = if is_zero(sum) {
            t1t1
        } else {
            let t2 = skew(sum);
            let t2t2 = mat_mul(&t2, &t2);
            [t1t1[0] - t2t2[0], t1t1[1] - t2t2[1], t1t1[2] - t2t2[2]]
        };
        self.i = added(&self.i, &scaled(&d, self.mass));
        self.g = self.g + t;
    }

    fn transform(&mut self, q: Quat, p: Vec3) {
        self.rotate(&from_quat(q));
        self.translate(p);
    }

    pub(super) fn scale_density(&mut self, s: f32) {
        self.i = scaled(&self.i, s);
        self.mass *= s;
    }

    fn add(&mut self, it: &Inertia) {
        let total = self.mass + it.mass;
        let inv = 1.0 / total;
        self.g = (self.g * self.mass + it.g * it.mass) * inv;
        self.mass = total;
        self.i = added(&self.i, &it.i);
    }
}

/// `PxMassProperties::rotateInertia`: `m · I · mᵀ`, m = PxMat33(q).
fn rotate_inertia(i: &Mat, q: Quat) -> Mat {
    let m = from_quat(q);
    mat_mul(&mat_mul(&m, i), &transpose(&m))
}

/// `PxMassProperties::scaleInertia`.
fn scale_inertia(i: &Mat, rot: Quat, s: Vec3) -> Mat {
    let l = rotate_inertia(i, rot);
    let d = v3(at(&l, 0, 0), at(&l, 1, 1), at(&l, 2, 2));
    let h = d.dot(v3(0.5, 0.5, 0.5));
    let xyz2 = v3(h, h, h) - d;
    let s2 = v3(xyz2.x * s.x * s.x, xyz2.y * s.y * s.y, xyz2.z * s.z * s.z);
    let (xx, yy, zz) = (s2.y + s2.z, s2.z + s2.x, s2.x + s2.y);
    let xy = at(&l, 0, 1) * s.x * s.y;
    let xz = at(&l, 0, 2) * s.x * s.z;
    let yz = at(&l, 1, 2) * s.y * s.z;
    let m = [v3(xx, xy, xz), v3(xy, yy, yz), v3(xz, yz, zz)];
    rotate_inertia(&scaled(&m, s.x * s.y * s.z), quat(-rot.x, -rot.y, -rot.z, rot.w))
}

/// One shape's unit-density inertia in the actor frame (computeMassAndInertia's switch); `Err(type)` when unported.
fn shape_inertia(s: &Shape) -> Result<Inertia, u32> {
    let mut it = match &s.geom {
        Geom::Sphere { radius } => Inertia::sphere(*radius),
        Geom::Box { half } => Inertia::cuboid(*half),
        Geom::Capsule { radius, half_height } => Inertia::capsule(*radius, *half_height),
        Geom::Convex { scale, scale_rot, mass, .. } => {
            let (mut m, mut i, mut com) = (mass.mass, mass.inertia, mass.com);
            if !(scale.x == 1.0 && scale.y == 1.0 && scale.z == 1.0) {
                m *= scale.x * scale.y * scale.z;
                let r = rotate(*scale_rot, com);
                com = rotate_inv(*scale_rot, v3(scale.x * r.x, scale.y * r.y, scale.z * r.z));
                i = scale_inertia(&i, *scale_rot, *scale);
            }
            Inertia { i, g: com, mass: m }
        }
    };
    it.transform(s.local.q, s.local.p);
    Ok(it)
}

/// `computeMassAndInertia` with one mass for every simulation shape, `includeNonSimShapes` false: `None` for an
/// unported geometry (vanilla's error path), else the sum scaled to `mass` (zero mass without simulation shapes).
pub fn compute(shapes: &[Shape], mass: f32) -> Result<Inertia, u32> {
    let mut sum = Inertia::ZERO;
    let mut n = 0;
    for s in shapes.iter().filter(|s| s.flags & SIMULATION_SHAPE != 0) {
        sum.add(&shape_inertia(s)?);
        n += 1;
    }
    if n > 0 {
        sum.scale_density(mass / sum.mass);
    }
    Ok(sum)
}

fn indexed_rotation(axis: usize, s: f32, c: f32) -> Quat {
    let mut v = [0.0f32; 3];
    v[axis] = s;
    quat(v[0], v[1], v[2], c)
}

/// `PxDiagonalize`: Jacobi rotations as quaternions; the diagonal and the mass frame.
pub fn diagonalize(m: &Mat) -> (Vec3, Quat) {
    let mut q = Quat::IDENTITY;
    let mut d = *m;
    for _ in 0..24 {
        let axes = from_quat(q);
        d = mat_mul(&mat_mul(&transpose(&axes), m), &axes);
        let (d0, d1, d2) = (at(&d, 1, 2).abs(), at(&d, 0, 2).abs(), at(&d, 0, 1).abs());
        let a = if d0 > d1 && d0 > d2 { 0 } else if d1 > d2 { 1 } else { 2 };
        let (a1, a2) = ((a + 1) % 3, (a + 2) % 3);
        let off = at(&d, a1, a2);
        let gap = at(&d, a1, a1) - at(&d, a2, a2);
        if off == 0.0 || gap.abs() > 2e6 * (2.0 * off).abs() {
            break;
        }
        let w = gap / (2.0 * off);
        let absw = w.abs();
        let r = if absw > 1000.0 {
            indexed_rotation(a, 1.0 / (4.0 * w), 1.0)
        } else {
            let t = 1.0 / (absw + (w * w + 1.0).sqrt());
            let h = 1.0 / (t * t + 1.0).sqrt();
            let sign = if w >= 0.0 { 1.0 } else { -1.0 };
            indexed_rotation(a, ((1.0 - h) / 2.0).sqrt() * sign, ((1.0 + h) / 2.0).sqrt())
        };
        q = super::body::normalized(quat_mul(q, r));
    }
    (v3(d[0].x, d[1].y, d[2].z), q)
}

/// What `setMassAndUpdateInertia(body, mass, com, false)` hands setMass, setMassSpaceInertiaTensor and
/// setCMassLocalPose: (mass, diagonal, frame q, frame p). `actor` answers the body's getWorldBounds(1.01) and
/// getGlobalPose, which only an ill-conditioned tensor reads (`mass_aabb`).
pub fn set_mass_and_update_inertia(shapes: &[Shape], mass: f32, com: Option<Vec3>, actor: impl FnOnce() -> Result<super::mass_aabb::Actor, String>) -> Result<(f32, Vec3, Quat, Vec3), String> {
    let mut it = compute(shapes, mass).map_err(|t| format!("PxRigidBodyExt::setMassAndUpdateInertia: geometry type {t}"))?;
    let (mut diag, mut orient) = (Vec3::ONE, Quat::IDENTITY);
    let mut p = com.unwrap_or(Vec3::ZERO);
    if it.mass != 0.0 {
        match com {
            Some(c) => it.translate(-c),
            None => {
                p = it.g;
                it.translate(-it.g);
            }
        }
        (diag, orient) = diagonalize(&it.i);
        if !(diag.x > 0.0 && diag.y > 0.0 && diag.z > 0.0) {
            (diag, orient) = (super::mass_aabb::box_tensor(it.mass, &actor()?), Quat::IDENTITY);
        }
    }
    Ok((mass, diag, orient, p))
}

/// Whether Unity's update (0x15c2aa0) computes from the shapes: some shape is not a trigger (the first such one
/// decides by not being a heightfield, which `Geom` has no case for). Else it keeps the mass and sets a (1,1,1)
/// tensor in an identity frame at the explicit centre of mass.
pub fn computes(shapes: &[Shape]) -> bool {
    shapes.iter().any(|s| s.flags & TRIGGER_SHAPE == 0)
}

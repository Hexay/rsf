//! A collider's shape pose in its Rigidbody's actor frame, as Unity sets it on a transform change
//! (UnityPlayer.so 26139947 0xd65520, BoxCollider's 0xd650a0 → `setLocalPose`; SIMD lanes as scalar f32).

use crate::library::Trs;
use crate::math::unity::{mul_hierarchy, scale_mul_quat, transform_point_native};
use crate::math::{Quat, Vec3, quat, v3};

/// `p` through `chain` (root first) leaf-up, the leaf's own level included.
fn point(chain: &[Trs], p: Vec3) -> Vec3 {
    chain.iter().rev().fold(p, |p, n| transform_point_native(n.rotation, n.position, n.scale, p))
}

/// The leaf's world rotation: its own, then each ancestor's `rot · scaleMulQuat(scale, q)`.
fn rotation(chain: &[Trs]) -> Quat {
    let Some((leaf, up)) = chain.split_last() else { return Quat::IDENTITY };
    up.iter().rev().fold(leaf.rotation, |q, a| mul_hierarchy(a.rotation, scale_mul_quat(a.scale, q)))
}

/// The rotation matrix's columns, products as `(±2a)·b`; each column adds its identity column, so `−0` lanes
/// leave as `+0`.
fn columns(q: Quat) -> [Vec3; 3] {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let t = |a: f32, b: f32| (2.0 * a) * b;
    [
        v3((-t(z, z) + -t(y, y)) + 1.0, (t(z, w) + t(y, x)) + 0.0, (t(z, x) + -t(y, w)) + 0.0),
        v3((t(x, y) + -t(z, w)) + 0.0, (-t(x, x) + -t(z, z)) + 1.0, (t(x, w) + t(z, y)) + 0.0),
        v3((t(y, w) + t(x, z)) + 0.0, (t(y, z) + -t(x, w)) + 0.0, (-t(y, y) + -t(x, x)) + 1.0),
    ]
}

/// `(v.y·b + v.z·c) + v.x·a`: `v` through the columns `[a, b, c]`.
fn apply(m: &[Vec3; 3], v: Vec3) -> Vec3 {
    let lane = |i: usize| {
        let c = |k: usize| [m[k].x, m[k].y, m[k].z][i];
        (v.y * c(1) + v.z * c(2)) + v.x * c(0)
    };
    v3(lane(0), lane(1), lane(2))
}

/// Shoemake's branches on `m00` and `m11 ∓ m22`, then lane-paired norms: x/z by `(s0+s1)+(s2+s3)`, y/w by
/// `(s0+s3)+(s1+s2)`.
fn to_quat(n: &[Vec3; 3]) -> Quat {
    let (m00, m10, m20) = (n[0].x, n[0].y, n[0].z);
    let (m01, m11, m21) = (n[1].x, n[1].y, n[1].z);
    let (m02, m12, m22) = (n[2].x, n[2].y, n[2].z);
    let q = if m00 >= 0.0 {
        let t4 = m11 + m22;
        if t4 >= 0.0 {
            [m21 - m12, m02 - m20, m10 - m01, (1.0 + m00) + t4]
        } else {
            [(1.0 + m00) - t4, m10 + m01, m20 + m02, m21 - m12]
        }
    } else {
        let t4 = m11 - m22;
        if t4 >= 0.0 {
            [m10 + m01, (1.0 - m00) + t4, m12 + m21, m02 - m20]
        } else {
            [m20 + m02, m21 + m12, (1.0 - m00) - t4, m10 - m01]
        }
    };
    let s = q.map(|c| c * c);
    let k02 = 1.0 / ((s[3] + s[2]) + (s[1] + s[0])).sqrt();
    let k13 = 1.0 / ((s[0] + s[3]) + (s[2] + s[1])).sqrt();
    quat(q[0] * k02, q[1] * k13, q[2] * k02, q[3] * k13)
}

/// A shape's collider (tools/tap PxShapes.Owners words): its owning entity, collider kind (1 box), center, and the
/// transform levels below the owner's down to the collider's, root first.
pub struct Owner {
    pub entity: u64,
    pub kind: u32,
    pub center: Vec3,
    pub levels: Vec<Trs>,
    /// Each of the owning module's conditionals holding the collider (nested ones too) and the collider's order
    /// under it.
    pub conditionals: Vec<(u32, u32)>,
}

/// `None` for a shape no collider was matched to (empty words) or short words.
pub fn owner(w: &[u32]) -> Option<Owner> {
    let f = |i: usize| w.get(i).map(|&b| f32::from_bits(b));
    let v = |i: usize| Some(v3(f(i)?, f(i + 1)?, f(i + 2)?));
    let n = *w.get(6)? as usize;
    let levels = (0..n)
        .map(|k| {
            let at = 7 + 10 * k;
            Some(Trs { position: v(at)?, rotation: quat(f(at + 3)?, f(at + 4)?, f(at + 5)?, f(at + 6)?), scale: v(at + 7)? })
        })
        .collect::<Option<Vec<_>>>()?;
    let at = 7 + 10 * n;
    let m = w.get(at).map_or(0, |&m| m as usize);
    let conditionals = w.get(at + 1..at + 1 + 2 * m).map_or_else(Vec::new, |c| c.chunks(2).map(|p| (p[0], p[1])).collect());
    Some(Owner { entity: u64::from(w[0]) | u64::from(w[1]) << 32, kind: w[2], center: v(3)?, levels, conditionals })
}

impl super::body::Body {
    /// Native NpShape::setLocalPose (0x1ed4b30): shape `i`'s pose words (q 2–5, p 6–8), `q` normalized.
    pub fn set_shape_local_pose(&mut self, i: usize, p: Vec3, q: Quat) {
        let q = super::body::normalized(q);
        if let Some(w) = self.shapes.get_mut(i).filter(|w| w.len() >= 9) {
            w[2..9].copy_from_slice(&[q.x, q.y, q.z, q.w, p.x, p.y, p.z].map(f32::to_bits));
        }
    }

    /// Unity's transform sync for the `moved` owners: each of their shapes, in getShapes order [inferred from the
    /// one camper capture: the bbq's two boxes in that order], re-placed (`box_local_pose`, setLocalPose) and the mass
    /// distribution re-derived after each — BoxCollider 0xd650a0 then the Rigidbody's update 0xd7a850, one round per
    /// shape, none for a pose that comes out the same (a loaded camper's hood, det-ai-short 11914). `chain(net id)` is
    /// the owner's transform chain, `body` the Rigidbody's, root first.
    pub fn sync_moved(&mut self, moved: &[u64], chain: impl Fn(u64) -> Option<Vec<Trs>>, body: &[Trs]) -> Result<(), String> {
        for i in 0..self.shapes.len() {
            let Some(o) = self.owners.get(i).and_then(|w| owner(w)).filter(|o| moved.contains(&o.entity)) else { continue };
            if o.kind != 1 {
                return Err(format!("shape pose: collider kind {} not ported", o.kind));
            }
            let mut collider = chain(o.entity).ok_or_else(|| format!("shape pose: owner {} has no transform", o.entity))?;
            collider.extend(o.levels);
            let (p, q) = box_local_pose(&collider, o.center, body);
            let before = self.shapes[i].clone();
            self.set_shape_local_pose(i, p, q);
            if self.shapes[i] != before {
                self.update_mass_distribution()?;
            }
        }
        Ok(())
    }

    /// Conditional `k` of module `module` deactivated: its colliders' shapes (nested conditionals' too) leave the actor
    /// in `off`, their orders under it as the hierarchy's deactivation reaches them (OnDisable per collider), each
    /// NpShapeManager::detachShape's `replaceWithLast` (`swap_remove`) then one mass round — the hook log's
    /// 50 → 49 → 48 → 47 (research/vehicles/car-sim.md § Push 7).
    pub fn remove_conditional_shapes(&mut self, module: u64, k: u32, off: &[u32]) -> Result<(), String> {
        let tagged = |w: &Vec<u32>| {
            let o = owner(w).filter(|o| o.entity == module)?;
            o.conditionals.iter().find(|c| c.0 == k).map(|c| c.1)
        };
        for &order in off {
            let Some(i) = self.owners.iter().position(|w| tagged(w) == Some(order)) else { continue };
            let shape = self.shapes.swap_remove(i);
            self.detached.push((shape, self.owners.swap_remove(i)));
            self.update_mass_distribution()?;
        }
        Ok(())
    }

    /// Conditional `k` of module `module` activated: its detached colliders whose every holding conditional is now
    /// active (`active(index)`; a nested one under an inactive conditional stays off) come back in their order under it
    /// (OnEnable per collider), each NpShapeManager::attachShape's append, placed by `place` (`None` keeps the stored
    /// pose), then one mass round. [inferred: Unity enables a hierarchy in GetComponentsInChildren order, the order
    /// the detach rounds showed]
    pub fn attach_conditional_shapes(&mut self, module: u64, k: u32, active: impl Fn(u32) -> bool, place: impl Fn(&Owner) -> Result<Option<(Vec3, Quat)>, String>) -> Result<(), String> {
        let order = |w: &Vec<u32>| {
            let o = owner(w).filter(|o| o.entity == module && o.conditionals.iter().all(|c| active(c.0)))?;
            o.conditionals.iter().find(|c| c.0 == k).map(|c| c.1)
        };
        let mut orders: Vec<u32> = self.detached.iter().filter_map(|(_, w)| order(w)).collect();
        orders.sort_unstable();
        for at in orders {
            let Some(i) = self.detached.iter().position(|(_, w)| order(w) == Some(at)) else { continue };
            let (shape, words) = self.detached.remove(i);
            let pose = owner(&words).map(|o| place(&o)).transpose()?.flatten();
            self.shapes.push(shape);
            self.owners.push(words);
            if let Some((p, q)) = pose {
                self.set_shape_local_pose(self.shapes.len() - 1, p, q);
            }
            self.update_mass_distribution()?;
        }
        Ok(())
    }
}

/// Native, BoxCollider's shape pose (0xd65520): `center` through the collider's chain and its world rotation,
/// both into the frame of the body's transform (`body`, root first): position `Rᵀ·p − Rᵀ·p_body`, rotation
/// `Rᵀ·R_collider` back to a quaternion. Not yet normalized as `PxShape::setLocalPose` stores it.
pub fn box_local_pose(collider: &[Trs], center: Vec3, body: &[Trs]) -> (Vec3, Quat) {
    let pc = point(collider, center);
    let c = columns(rotation(collider));
    let pb = match body.split_last() {
        Some((leaf, up)) => point(up, leaf.position),
        None => Vec3::ZERO,
    };
    let r = columns(rotation(body));
    let t = [v3(r[0].x, r[1].x, r[2].x), v3(r[0].y, r[1].y, r[2].y), v3(r[0].z, r[1].z, r[2].z)];
    let lane = |i: usize| {
        let c = |k: usize| [t[k].x, t[k].y, t[k].z][i];
        ((-pb.y * c(1) - pb.z * c(2)) - pb.x * c(0), (pc.y * c(1) + pc.z * c(2)) + pc.x * c(0))
    };
    let (a, b) = (lane(0), lane(1));
    let cz = lane(2);
    let p = v3(a.1 + a.0, b.1 + b.0, cz.1 + cz.0);
    (p, to_quat(&[apply(&t, c[0]), apply(&t, c[1]), apply(&t, c[2])]))
}

/// A capsule's shape rotation: [`box_local_pose`]'s, the collider's world rotation first turned by `turn` (PhysX's
/// capsule axis is X). Bit-exact on 499 recorded capsules at attach (car-sim.md § d2 (d)); a PxQuat product in place
/// of Unity's gives the same bits on all of them. TODO(exact): the native capsule setter isn't read.
pub fn capsule_local_rotation(collider: &[Trs], body: &[Trs], turn: Quat) -> Quat {
    let c = columns(mul_hierarchy(rotation(collider), turn));
    let r = columns(rotation(body));
    let t = [v3(r[0].x, r[1].x, r[2].x), v3(r[0].y, r[1].y, r[2].y), v3(r[0].z, r[1].z, r[2].z)];
    to_quat(&[apply(&t, c[0]), apply(&t, c[1]), apply(&t, c[2])])
}

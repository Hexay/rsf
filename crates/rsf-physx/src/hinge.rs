//! Unity's HingeJoint as the PhysX joint it makes of it: X is the twist axis, everything else is locked
//! (docs: research/vehicles/wheelcollider.md § Hinge). The data words are checked against a ram's and a sidecar's live joints.

use rsf_physics::{Vec3, v3};
use rsf_unity::unity::normalized_v;
use rsf_unity::unity::transform::{
    Local, inverse_transform_direction, inverse_transform_point, local, transform_direction, transform_point, world_position, world_rotation,
};

use crate::World;
use crate::joints::{D6, Joint, Revolute};

/// `sizeof(D6JointData)` in words.
pub(crate) const WORDS: usize = 120;
/// eCOLLISION_ENABLED off; the flags Unity's own constraint carries.
pub(crate) const FLAGS: u16 = 0x430;
pub(crate) const MAX: f32 = f32::MAX;

/// The serialized HingeJoint, for an axis across the body's Y: a D6 joint with `useSpring` (a ram's door), else a
/// revolute one (a sidecar's, tap sidecar-drive-v1).
/// TODO(exact): a live sidecar's frames carry 1e-14 of rounding noise in q, which these leave out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hinge {
    pub anchor: Vec3,
    /// Unit length.
    pub axis: Vec3,
    /// `limits.bounciness`.
    pub bounciness: f32,
    pub use_spring: bool,
    pub mass_scale: f32,
    pub connected_mass_scale: f32,
    /// `limits.min` and `max` in degrees, `bounceMinVelocity`.
    pub min: f32,
    pub max: f32,
    pub bounce_min_velocity: f32,
    pub spring: f32,
    pub damper: f32,
    pub break_force: f32,
    pub break_torque: f32,
}

/// Unity's native Deg2Rad; the joint frame's half turn swaps the limits' signs.
pub(crate) fn radians(a: f32) -> f32 {
    (a / 360.0 + a / 360.0) * std::f32::consts::PI
}

/// `PxQuat(PxMat33)`, `c` the columns.
pub(crate) fn basis_rotation(c: [Vec3; 3]) -> [f32; 4] {
    let [a, b, c] = c;
    let (t, q) = if c.z < 0.0 {
        if a.x > b.y {
            let t = 1.0 + a.x - b.y - c.z;
            (t, [t, a.y + b.x, c.x + a.z, b.z - c.y])
        } else {
            let t = 1.0 - a.x + b.y - c.z;
            (t, [a.y + b.x, t, b.z + c.y, c.x - a.z])
        }
    } else if a.x < -b.y {
        let t = 1.0 - a.x - b.y + c.z;
        (t, [c.x + a.z, b.z + c.y, t, a.y - b.x])
    } else {
        let t = 1.0 + a.x + b.y + c.z;
        (t, [b.z - c.y, c.x - a.z, a.y - b.x, t])
    };
    q.map(|v| v * (0.5 / t.sqrt()))
}

impl Hinge {
    /// The joint between `body` (its transform chain) and the connected body's `other`, made where they stand: the
    /// connected anchor is configured from the world anchor, so both frames keep its rounding.
    /// TODO(exact): checked against one ram's words, unrotated; a dump of `jobj` for a turned one settles the roundings.
    pub fn frames(&self, body: &[Local], other: &[Local]) -> [[f32; 7]; 2] {
        let at = transform_point(body, self.anchor);
        // from the body's own actor pose, which holds its rounded world position
        let actor = [local(world_position(body), world_rotation(body))];
        let (p0, p1) = (inverse_transform_point(&actor, at), inverse_transform_point(other, at));
        // the axis and the normal (−Y) seen from the other body, as a basis [inferred: unit vectors, PhysX's conversion]
        let seen = |v: Vec3| normalized_v(inverse_transform_direction(other, transform_direction(&actor, v)));
        let normal = v3(0.0, -1.0, 0.0);
        let q0 = basis_rotation([self.axis, normal, self.axis.cross(normal)]);
        let (x, y) = (seen(self.axis), seen(normal));
        let q1 = basis_rotation([x, y, x.cross(y)]);
        [[q0[0], q0[1], q0[2], q0[3], p0.x, p0.y, p0.z], [q1[0], q1[1], q1[2], q1[3], p1.x, p1.y, p1.z]]
    }

    /// From body `a`, which has the HingeJoint, to its `connectedBody` `b`.
    pub fn join(&self, w: &mut World, a: u32, b: u32, local: [[f32; 7]; 2]) -> Option<Joint> {
        if self.use_spring { w.d6_joint(a, Some(b), &self.d6(local)) } else { w.revolute_joint(a, b, &self.revolute(local)) }
    }

    /// `limits.contactDistance` 0 is 1e-5 on the live joint.
    fn revolute(&self, local: [[f32; 7]; 2]) -> Revolute {
        let values = [self.mass_scale, self.connected_mass_scale, self.bounciness, self.bounce_min_velocity, 1e-5, -radians(self.min), -radians(self.max)];
        Revolute { local, values, flags: 0x30, break_force: self.break_force, break_torque: self.break_torque }
    }

    pub fn d6(&self, local: [[f32; 7]; 2]) -> D6 {
        let mut d = [0.0f32; WORDS];
        d[0..4].copy_from_slice(&[self.mass_scale, self.mass_scale, self.connected_mass_scale, self.connected_mass_scale]);
        // the distance, linear X/Y/Z, swing and pyramid limits: PhysX's defaults, unused as those axes are locked
        (d[30], d[31]) = (0.01, MAX);
        for at in [33, 40, 47] {
            d[at] = 2.0;
            d[at + 3] = 0.01;
            (d[at + 4], d[at + 5]) = (MAX / 3.0, -MAX / 3.0);
        }
        (d[53], d[54]) = (self.bounciness, self.bounce_min_velocity);
        let (upper, lower) = (-radians(self.min), -radians(self.max));
        d[57] = 0.1f32.min(0.49 * (upper - lower));
        (d[58], d[59]) = (upper, lower);
        let right = std::f32::consts::FRAC_PI_2;
        (d[61], d[64], d[65], d[66], d[68]) = (0.5, 0.1, right, right, 0.5);
        d[72..76].copy_from_slice(&[-right, right, -right, right]);
        for at in [78, 82, 86, 90, 94, 98] {
            d[at] = MAX;
        }
        (d[92], d[93]) = (self.spring, self.damper);
        d[100..104].copy_from_slice(&[-0.0, -0.0, -0.0, 1.0]);
        (d[116], d[117], d[118]) = (1e-6, 1e10, std::f32::consts::PI);
        let mut data: Vec<u32> = d.iter().map(|x| x.to_bits()).collect();
        // eTWIST eLIMITED; its drive is an acceleration
        (data[23], data[95]) = (1, 1);
        D6 { local, data, flags: FLAGS, break_force: self.break_force, break_torque: self.break_torque }
    }
}

#[cfg(test)]
mod tests {
    use rsf_physics::quat;

    use super::*;

    fn v(b: [u32; 3]) -> Vec3 {
        v3(f32::from_bits(b[0]), f32::from_bits(b[1]), f32::from_bits(b[2]))
    }

    fn ram() -> Hinge {
        Hinge {
            anchor: v([0, 0, 0x3c23_d70a]),
            axis: v3(1.0, 0.0, 0.0),
            bounciness: 0.0,
            use_spring: true,
            mass_scale: 1.0,
            connected_mass_scale: f32::from_bits(0x3727_c5ac),
            min: f32::from_bits(0xc311_0000),
            max: 0.0,
            bounce_min_velocity: f32::from_bits(0x3e4c_cccd),
            spring: 1000.0,
            damper: 200.0,
            break_force: 600_000.0,
            break_torque: 600_000.0,
        }
    }

    /// `joint d6` of ramland-6 (build 26139947): its words, zeroes, c2b (4..18, derived at every prepare) and pointers aside.
    const LIVE: [(usize, u32); 60] = [
        (0, 0x3f80_0000), (1, 0x3f80_0000), (2, 0x3727_c5ac), (3, 0x3727_c5ac), (23, 1), (30, 0x3c23_d70a), (31, 0x7f7f_ffff),
        (33, 0x4000_0000), (36, 0x3c23_d70a), (37, 0x7eaa_aaaa), (38, 0xfeaa_aaaa), (40, 0x4000_0000), (43, 0x3c23_d70a),
        (44, 0x7eaa_aaaa), (45, 0xfeaa_aaaa), (47, 0x4000_0000), (50, 0x3c23_d70a), (51, 0x7eaa_aaaa), (52, 0xfeaa_aaaa),
        (54, 0x3e4c_cccd), (57, 0x3dcc_cccd), (58, 0x4021_f771), (59, 0x8000_0000), (61, 0x3f00_0000), (64, 0x3dcc_cccd),
        (65, 0x3fc9_0fdb), (66, 0x3fc9_0fdb), (68, 0x3f00_0000), (72, 0xbfc9_0fdb), (73, 0x3fc9_0fdb), (74, 0xbfc9_0fdb),
        (75, 0x3fc9_0fdb), (78, 0x7f7f_ffff), (82, 0x7f7f_ffff), (86, 0x7f7f_ffff), (90, 0x7f7f_ffff), (92, 0x447a_0000),
        (93, 0x4348_0000), (94, 0x7f7f_ffff), (95, 1), (98, 0x7f7f_ffff), (100, 0x8000_0000), (101, 0x8000_0000),
        (102, 0x8000_0000), (103, 0x3f80_0000), (116, 0x3586_37bd), (117, 0x5015_02f9), (118, 0x4049_0fdb),
        (20, 0), (21, 0), (22, 0), (24, 0), (25, 0), (53, 0), (55, 0), (56, 0), (76, 0), (77, 0), (88, 0), (89, 0),
    ];

    /// Motorbike 24112 of sidecar-drive-v1 as it was spawned: its `joint revolute` words and `jobj` frames.
    #[test]
    fn a_sidecar_hinge_gives_unitys_revolute_joint() {
        let h = Hinge { anchor: Vec3::ZERO, axis: v3(0.0, 0.0, 1.0), bounciness: 0.05, use_spring: false, min: -45.0, max: 15.0, spring: 0.0, damper: 0.0, ..ram() };
        let bike = local(v([0xc31b_0000, 0x40a3_3333, 0x43c7_0000]), quat(0.0, f32::from_bits(0xbf35_04f4), 0.0, f32::from_bits(0x3f35_04f4)));
        let hinge = local(v([0, 0x3eae_a4a8, 0]), quat(-0.0, -0.0, -0.0, 1.0));
        let r = h.revolute(h.frames(&[bike, hinge], &[bike]));
        let words = r.values.map(f32::to_bits);
        assert_eq!(words, [0x3f80_0000, 0x3727_c5ac, 0x3d4c_cccd, 0x3e4c_cccd, 0x3727_c5ac, 0x3f49_0fdb, 0xbe86_0a92], "{words:08x?}");
        let half = std::f32::consts::FRAC_1_SQRT_2;
        for f in r.local {
            assert!(f.iter().zip([half, 0.0, half, 0.0]).all(|(a, b)| (a - b).abs() < 2e-7), "{f:?}");
        }
        assert!(r.local[0][4..] == [0.0; 3], "{:?}", r.local[0]);
        let live = v([0xb560_9ec9, 0x3eae_a4c0, 0x337b_1254]);
        let ours = v3(r.local[1][4], r.local[1][5], r.local[1][6]);
        println!("connected anchor {:08x?}", [ours.x, ours.y, ours.z].map(f32::to_bits));
        assert!((ours - live).length() < 2e-6, "{ours:?} not {live:?}");
    }

    #[test]
    fn a_ram_hinge_gives_unitys_joint_words() {
        let d = ram().d6([[0.0; 7]; 2]);
        let wrong: Vec<String> = LIVE.iter().filter(|(i, w)| d.data[*i] != *w).map(|(i, w)| format!("{i}: {:08x} not {w:08x}", d.data[*i])).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        let listed: Vec<usize> = LIVE.iter().map(|l| l.0).collect();
        assert!((0..WORDS).all(|i| listed.contains(&i) || d.data[i] == 0));
    }

    /// A body hung 1 m beside its hinge on a kinematic one: the spring holds it near the hinge's zero angle, the anchor
    /// stays, and the joint goes before its bodies with the scene's own id back.
    #[test]
    fn a_hinge_with_a_given_id_holds_its_body() {
        use crate::{Body, SceneCfg, Shape, World};
        let _one = crate::one_world();
        let mut w = World::new(&SceneCfg::default()).expect("scene");
        let shape = [Shape::new(Shape::BOX, 0.5, 0.05, 0.5)];
        let at = |z: f32| [0.0, 5.0, z, 0.0, 0.0, 0.0, 1.0];
        let post = w.add_dynamic(at(0.0), &shape, &Body::kinematic()).expect("post");
        let leaf = Body { mass: 100.0, inertia: [8.0, 16.0, 8.0], body_flags: 0, ..Body::kinematic() };
        let leaf = w.add_dynamic(at(1.0), &shape, &leaf).expect("leaf");
        let chain = |z: f32| [local(v3(0.0, 5.0, z), quat(0.0, 0.0, 0.0, 1.0))];
        let hinge = Hinge { anchor: v3(0.0, 0.0, -1.0), connected_mass_scale: 1.0, ..ram() };
        let mut j = w.d6_joint(leaf, Some(post), &hinge.d6(hinge.frames(&chain(1.0), &chain(0.0)))).expect("joint");
        j.set_constraint_id(7);
        j.set_constraint_id(9);
        for _ in 0..160 {
            w.step(0.0625);
        }
        let s = w.state(leaf);
        let r = ((s.p[1] - 5.0).powi(2) + s.p[2].powi(2)).sqrt();
        assert!((r - 1.0).abs() < 0.01 && s.p[2] > 0.9, "{:?}", s.p);
        drop(j);
        w.remove_dynamic(leaf);
        w.step(0.0625);
    }

    /// `jobj` of the same joint: mLocalPose[2],the ram at (13, 17.99, -123) unrotated.
    #[test]
    fn a_ram_hinge_is_anchored_where_unity_anchors_it() {
        let car = [local(v([0x4150_0000, 0x418f_f921, 0xc2f6_0000]), quat(0.0, 0.0, 0.0, 1.0))];
        let s = f32::from_bits(0x3f35_04f4);
        let door = [car[0], local(v([0, 0x3f9d_d2fa, 0xc05e_0420]), quat(s, 0.0, 0.0, s))];
        let bits = ram().frames(&door, &car).map(|f| f.map(f32::to_bits));
        assert_eq!(bits[0], [0x3f80_0000, 0, 0, 0, 0, 0x3080_0000, 0x3c23_d801], "{bits:08x?}");
        assert_eq!(bits[1], [0xbf35_04f3, 0x8000_0000, 0, 0x3f35_04f3, 0, 0x3f9c_8b50, 0xc05e_0420], "{bits:08x?}");
    }

    /// The frames belong to the two bodies: turning the ram, its door with it, leaves them where they were.
    #[test]
    fn a_turned_ram_has_the_same_hinge_frames() {
        let s = f32::from_bits(0x3f35_04f4);
        let frames = |turn| {
            let car = [local(v3(13.0, 18.0, -123.0), turn)];
            ram().frames(&[car[0], local(v3(0.0, 1.233, -3.469), quat(s, 0.0, 0.0, s))], &car)
        };
        let flat = frames(quat(0.0, 0.0, 0.0, 1.0));
        // 40 degrees about Y, then 10 about X
        let turned = frames(quat(0.081_9, 0.340_7, -0.029_8, 0.936_1));
        let off = flat.iter().flatten().zip(turned.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(off < 1e-3, "{flat:?} {turned:?}");
    }
}

//! `TowingAttachment.AttachTo`'s ConfigurableJoint as the PhysX joint Unity makes of it: a D6 joint, all six axes limited.
//! Checked against the live joints of three towing horses (`joint d6`, `jobj`: docs/net/TAP.md), before and after `swapBodies`.

use rsf_physics::{Vec3, v3};
use rsf_unity::unity::transform::{
    Local, inverse_transform_direction, inverse_transform_point, local_to_world_no_scale, mul_columns_transposed, transform_direction, transform_point,
    world_rotation,
};
use rsf_unity::unity::{Rows3x4, multiply_point_3x4, multiply_vector, normalized_v};

use crate::World;
use crate::hinge::{FLAGS, MAX, WORDS, basis_rotation, radians};
use crate::joints::{D6, Joint};

/// `linearLimit.limit`, `linearLimitSpring`.
const REACH: f32 = 0.2;
const SPRING: f32 = 100_000.0;
const DAMPER: f32 = 100.0;
/// The limits' bounceThreshold.
const BOUNCE: f32 = 0.2;
/// enableCollision, projectionMode PositionAndRotation.
const TOW_FLAGS: u16 = FLAGS | 0x8 | 0x6;

/// `TowConfig.Combine`'s limits, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub x: (f32, f32),
    pub y: f32,
    pub z: f32,
}

/// `transform.worldToLocalMatrix` of an unscaled body.
fn world_to_local(chain: &[Local]) -> Rows3x4 {
    let (c, p) = local_to_world_no_scale(chain);
    let t = mul_columns_transposed(&c, v3(-p.x, -p.y, -p.z));
    [[c[0].x, c[0].y, c[0].z, t.x], [c[1].x, c[1].y, c[1].z, t.y], [c[2].x, c[2].y, c[2].z, t.z]]
}

/// Both joint frames where the bodies stand: `a` tows at its local `anchor`, `b` is held at `connected`; the axis is `b`'s
/// right, the secondary axis its up. Gotcha: each anchor goes through the world twice, in the script and in the engine.
/// TODO(exact): the rotations' last bits (up to 1e-7 off in the three live joints).
pub fn frames(a: &[Local], anchor: Vec3, b: &[Local], connected: Vec3) -> [[f32; 7]; 2] {
    let into_a = world_to_local(a);
    let in_a = |v: Vec3| normalized_v(multiply_vector(&into_a, world_rotation(b).rotate(v)));
    let [axis, second] = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)].map(|v| transform_direction(a, in_a(v)));
    let frame = |body: &[Local], into: &Rows3x4, anchor: Vec3| {
        let scripted = multiply_point_3x4(into, transform_point(body, anchor));
        let p = inverse_transform_point(body, transform_point(body, scripted));
        let (x, y) = (inverse_transform_direction(body, axis), inverse_transform_direction(body, second));
        let q = basis_rotation([x, y, x.cross(y)]);
        [q[0], q[1], q[2], q[3], p.x, p.y, p.z]
    };
    [frame(a, &into_a, anchor), frame(b, &world_to_local(b), connected)]
}

fn d6(local: [[f32; 7]; 2], limits: Limits, break_force: f32) -> D6 {
    let mut d = [0.0f32; WORDS];
    d[0..4].fill(1.0);
    (d[27], d[28], d[29], d[31]) = (BOUNCE, SPRING, DAMPER, REACH);
    for at in [33, 40, 47] {
        d[at] = 2.0;
        d[at + 3] = 0.01;
        (d[at + 4], d[at + 5]) = (MAX / 3.0, -MAX / 3.0);
    }
    let (upper, lower) = (-radians(limits.x.0), -radians(limits.x.1));
    d[57] = 0.1f32.min(0.49 * (upper - lower));
    (d[54], d[58], d[59]) = (BOUNCE, upper, lower);
    (d[61], d[64], d[65], d[66], d[68]) = (BOUNCE, 0.1, radians(limits.y), radians(limits.z), 0.5);
    let right = std::f32::consts::FRAC_PI_2;
    d[72..76].copy_from_slice(&[-right, right, -right, right]);
    for at in [78, 82, 86, 90, 94, 98] {
        d[at] = MAX;
    }
    d[103] = 1.0;
    // projection: Unity's defaults, 0.1 m and 180 degrees
    (d[116], d[117], d[118]) = (1e-6, 0.1, std::f32::consts::PI);
    let mut data: Vec<u32> = d.iter().map(|x| x.to_bits()).collect();
    data[20..26].fill(1);
    // mUseDistanceLimit, mUseConeLimit
    data[119] = 0x0001_0001;
    D6 { local, data, flags: TOW_FLAGS, break_force, break_torque: MAX }
}

/// The joint from body `a` to `b`; `swapped`: `swapBodies`.
pub fn join(w: &mut World, (a, b): (u32, u32), frames: [[f32; 7]; 2], limits: Limits, break_force: f32, swapped: bool) -> Option<Joint> {
    if swapped {
        let back = Limits { x: (-limits.x.1, -limits.x.0), ..limits };
        w.d6_joint(b, Some(a), &d6([frames[1], frames[0]], back, break_force))
    } else {
        w.d6_joint(a, Some(b), &d6(frames, limits, break_force))
    }
}

#[cfg(test)]
mod tests {
    use rsf_physics::quat;
    use rsf_unity::unity::transform::local;

    use super::*;

    const LIMITS: Limits = Limits { x: (-30.0, 30.0), y: 60.0, z: 55.0 };

    fn v(b: [u32; 3]) -> Vec3 {
        let [x, y, z] = b.map(f32::from_bits);
        v3(x, y, z)
    }

    fn body(p: [u32; 3], q: [u32; 4]) -> [Local; 1] {
        let [x, y, z, w] = q.map(f32::from_bits);
        [local(v(p), quat(x, y, z, w))]
    }

    /// The live words of all three joints (tow-horse-v1), without the frames and the words stock derives.
    #[test]
    fn a_tow_joint_has_unitys_words() {
        let d = d6([[0.0; 7]; 2], LIMITS, 1e20);
        let linear = [(27, 0x3e4c_cccd), (28, 0x47c3_5000), (29, 0x42c8_0000), (31, 0x3e4c_cccd)];
        let axes = [33, 40, 47].into_iter().flat_map(|i| [(i, 0x4000_0000), (i + 3, 0x3c23_d70a), (i + 4, 0x7eaa_aaaa), (i + 5, 0xfeaa_aaaa)]);
        let twist = [(54, 0x3e4c_cccd), (57, 0x3dcc_cccd), (58, 0x3f06_0a92), (59, 0xbf06_0a92)];
        let swing = [(61, 0x3e4c_cccd), (64, 0x3dcc_cccd), (65, 0x3f86_0a92), (66, 0x3f75_be0b), (68, 0x3f00_0000)];
        let pyramid = [(72, 0xbfc9_0fdb), (73, 0x3fc9_0fdb), (74, 0xbfc9_0fdb), (75, 0x3fc9_0fdb)];
        let drives = [78, 82, 86, 90, 94, 98].map(|i| (i, 0x7f7f_ffff));
        let ends = [(103, 0x3f80_0000), (116, 0x3586_37bd), (117, 0x3dcc_cccd), (118, 0x4049_0fdb), (119, 0x0001_0001)];
        let ones = (0..4).map(|i| (i, 0x3f80_0000)).chain((20..26).map(|i| (i, 1)));
        let mut live = [0u32; WORDS];
        for (i, w) in linear.into_iter().chain(axes).chain(twist).chain(swing).chain(pyramid).chain(drives).chain(ends).chain(ones) {
            live[i] = w;
        }
        let wrong: Vec<String> = (0..WORDS).filter(|&i| d.data[i] != live[i]).map(|i| format!("{i}: {:08x} not {:08x}", d.data[i], live[i])).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    struct Towed {
        horse_y: u32,
        at: [u32; 3],
        turn: [u32; 4],
        anchor: [u32; 3],
        live: [[u32; 7]; 2],
    }

    const CATAPULT: Towed = Towed {
        horse_y: 0x4000_52ca,
        at: [0xc429_bcc6, 0x4007_acee, 0xc353_cca7],
        turn: [0x3909_068c, 0x3f40_c1a9, 0xbb82_1600, 0x3f28_76a0],
        anchor: [0, 0x3ee4_5a20, 0x405a_e148],
        live: [
            [0x3b49_8b0a, 0xb84d_6d90, 0xbb24_c073, 0x3f7f_ff7c, 0xb776_8000, 0x3f17_8d50, 0xbf8e_76f9],
            [0x3000_0000, 0x3380_0000, 0, 0x3f80_0000, 0xb781_0000, 0x3ee4_5a13, 0x405a_e0e0],
        ],
    };
    const BALLISTA: Towed = Towed {
        horse_y: 0x4000_524e,
        at: [0xc429_445b, 0x4003_368a, 0xc354_19c6],
        turn: [0x3bb4_d797, 0x3f40_9a17, 0xbc10_3790, 0x3f28_9f48],
        anchor: [0, 0x3f16_872b, 0x3fc5_6042],
        live: [
            [0x3c28_1816, 0xba6f_7e15, 0xbad6_7fd6, 0x3f7f_fc70, 0xb776_8000, 0x3f17_8d50, 0xbf8e_76f9],
            [0x3000_0000, 0x20c0_0000, 0x3040_0000, 0x3f80_0000, 0xb7ac_4000, 0x3f16_8729, 0x3fc5_6031],
        ],
    };
    const TOWER: Towed = Towed {
        horse_y: 0x4000_524e,
        at: [0xc429_9716, 0x4005_e17f, 0xc353_e5e7],
        turn: [0x3a19_a51c, 0x3f40_d43d, 0xbb27_93e4, 0x3f28_61cc],
        anchor: [0, 0x3f22_0c4a, 0x4032_9fbe],
        live: [
            [0x3b17_75e9, 0x39c5_8726, 0xbaa2_b1e7, 0x3f7f_ffc6, 0xb776_8000, 0x3f17_8d50, 0xbf8e_76f9],
            [0x2fc0_0000, 0x2010_0000, 0x2f40_0000, 0x3f80_0000, 0x377b_8000, 0x3f22_0c48, 0x4032_9e72],
        ],
    };

    /// The poses are those of the first fixed step after the attach. The catapult and the ballista were still settling, so
    /// their own anchors are only within an ulp (2^-14) of a world x of -678.
    #[test]
    fn a_tow_joint_is_anchored_where_unity_anchors_it() {
        for (still, t) in [(false, CATAPULT), (false, BALLISTA), (true, TOWER)] {
            let horse = body([0xc428_8000, t.horse_y, 0xc354_8000], [0, 0x3f40_c42a, 0, 0x3f28_748b]);
            let got = frames(&horse, v([0, 0x3f17_8d50, 0xbf8e_76c9]), &body(t.at, t.turn), v(t.anchor));
            let bits = got.map(|f| f.map(f32::to_bits));
            assert_eq!(bits[0][4..], t.live[0][4..], "{bits:08x?}");
            if still {
                assert_eq!(bits[1][4..], t.live[1][4..], "{bits:08x?}");
            }
            let off = |f: usize, i: std::ops::Range<usize>| i.map(|i| (got[f][i] - f32::from_bits(t.live[f][i])).abs()).fold(0.0, f32::max);
            assert!(off(0, 0..4).max(off(1, 0..4)) < 1e-7 && off(1, 4..7) < 1.0 / 16_384.0,"{bits:08x?}");
        }
    }
}

//! `TowingAttachment.AttachTo`'s ConfigurableJoint as the PhysX joint Unity makes of it: a D6 joint, all six axes limited.
//! TODO(exact): no live joint of this kind was dumped yet. The data words follow PhysX's layout and hinge.rs's evidence;
//! the contact distances, the frames' roundings and `swapBodies` want RamJointTap's `joint d6` line of a towing horse.

use rsf_physics::{Vec3, v3};
use rsf_unity::unity::normalized_v;
use rsf_unity::unity::transform::{Local, inverse_transform_direction, transform_direction};

use crate::World;
use crate::hinge::{FLAGS, MAX, WORDS, basis_rotation, radians};
use crate::joints::{D6, Joint};

/// `linearLimit.limit`, `linearLimitSpring`.
const REACH: f32 = 0.2;
const SPRING: f32 = 100_000.0;
const DAMPER: f32 = 100.0;
/// enableCollision, projectionMode PositionAndRotation.
const TOW_FLAGS: u16 = FLAGS | 0x8 | 0x6;

/// `TowConfig.Combine`'s limits, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub x: (f32, f32),
    pub y: f32,
    pub z: f32,
}

/// Both joint frames where the bodies stand: `a` tows at its local `anchor`, `b` is held at `connected`; the axis is `b`'s
/// right, the secondary axis its up.
pub fn frames(a: &[Local], anchor: Vec3, b: &[Local], connected: Vec3) -> [[f32; 7]; 2] {
    let in_a = |v: Vec3| normalized_v(inverse_transform_direction(a, transform_direction(b, v)));
    let (x, up) = (in_a(v3(1.0, 0.0, 0.0)), in_a(v3(0.0, 1.0, 0.0)));
    let z = normalized_v(x.cross(up));
    let y = z.cross(x);
    let in_b = |v: Vec3| normalized_v(inverse_transform_direction(b, transform_direction(a, v)));
    let (bx, by) = (in_b(x), in_b(y));
    let frame = |q: [f32; 4], p: Vec3| [q[0], q[1], q[2], q[3], p.x, p.y, p.z];
    [frame(basis_rotation([x, y, z]), anchor), frame(basis_rotation([bx, by, bx.cross(by)]), connected)]
}

fn d6(local: [[f32; 7]; 2], limits: Limits, break_force: f32) -> D6 {
    let mut d = [0.0f32; WORDS];
    d[0..4].fill(1.0);
    (d[28], d[29], d[31]) = (SPRING, DAMPER, REACH);
    for at in [33, 40, 47] {
        d[at] = 2.0;
        d[at + 3] = 0.01;
        (d[at + 4], d[at + 5]) = (MAX / 3.0, -MAX / 3.0);
    }
    let (upper, lower) = (-radians(limits.x.0), -radians(limits.x.1));
    d[57] = 0.1f32.min(0.49 * (upper - lower));
    (d[58], d[59]) = (upper, lower);
    (d[61], d[64], d[65], d[66], d[68]) = (0.5, 0.1, radians(limits.y), radians(limits.z), 0.5);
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

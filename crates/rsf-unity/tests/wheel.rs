//! `unity::wheel::suspension_frame` against Unity's live PxVehicleWheels4SimData (CarWheelTap `vsim`, out/car-sim/hist16,
//! build 26139947): the 3-module chassis upright and the 2-module one turned 90° (research/vehicles/wheelcollider.md).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::unity::transform::Local;
use rsf_unity::unity::wheel::{WheelSettings, moment_of_inertia, steer_radians, suspension_frame};

/// Vanilla's `steerAngle` set and read back (probe on a live car); the getter is `rad · 0.5 / π · 360` (0x1738120).
#[test]
fn steer_angle_reads_back_as_vanillas() {
    let pairs = [
        (0x3672_4354, 0),
        (0x3727_c5ab, 0),
        (0x3910_6390, 0x3910_6390),
        (0x3a83_126f, 0x3a83_126e),
        (0x3f00_0000, 0x3f00_0001),
        (0x4204_0000, 0x4204_0000),
        (0x42c8_0000, 0x42c8_0001),
        (0x4334_0000, 0x4334_0000),
        (0x4348_0000, 0x4348_0001),
        (0x43b3_fffd, 0x43b3_fffd),
        (0x43b4_0000, 0x43b4_0000),
        (0x43b4_8000, 0x43b4_0000),
        (0xc348_0000, 0xc348_0001),
    ];
    for (set, get) in pairs {
        let back = steer_radians(f(set)) * 0.5 / std::f32::consts::PI * 360.0;
        assert_eq!(back.to_bits(), get, "{}", f(set));
    }
    assert_ne!(steer_radians(f(0x3727_c5ac)), 0.0);
    assert_ne!(steer_radians(f(0xb727_c5ac)), 0.0);
    assert_eq!(steer_radians(f32::NAN), 0.0);
}

fn f(h: u32) -> f32 {
    f32::from_bits(h)
}

fn vb(h: [u32; 3]) -> Vec3 {
    v3(f(h[0]), f(h[1]), f(h[2]))
}

fn level(p: [u32; 3], q: [u32; 4]) -> Local {
    Local { position: vb(p), rotation: Quat { x: f(q[0]), y: f(q[1]), z: f(q[2]), w: f(q[3]) }, scale: v3(1.0, 1.0, 1.0) }
}

struct Car {
    tf: ([u32; 3], [u32; 4]),
    com: [u32; 3],
    wheel_rot: [u32; 4],
    /// wheel localPosition, then Unity's centre and force app point
    wheels: [([u32; 3], [u32; 3], [u32; 3]); 4],
}

fn check(car: &Car) {
    let settings = WheelSettings {
        center: v3(0.0, 0.0, 0.0),
        radius: f(0x3eb3_3333),
        suspension_distance: 0.25,
        target_position: 0.25,
        force_app_point_distance: 0.0,
    };
    let root = level(car.tf.0, car.tf.1);
    let shared = level([0; 3], [0, 0, 0, 0x3f80_0000]);
    let colliders = level([0; 3], [0x8000_0000, 0x8000_0000, 0x8000_0000, 0x3f80_0000]);
    for (k, (local, centre, app)) in car.wheels.iter().enumerate() {
        let chain = [root, shared, colliders, level(*local, car.wheel_rot)];
        let fr = suspension_frame(&chain, &[root], vb(car.com), &settings);
        let bits = |v: Vec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
        assert_eq!(bits(fr.centre), *centre, "wheel {k} centre");
        assert_eq!(bits(fr.force_app), *app, "wheel {k} force app");
        assert_eq!((fr.max_compression, fr.max_droop), (0.1875, 0.0625), "wheel {k} travel");
    }
}

/// Radius and MOI words of the live wheels of det-ai-short's cars 11994, 11822 and 11870 (mass 25).
#[test]
fn moment_of_inertia_from_the_scaled_radius() {
    for (radius, moi) in [(0x3eb3_3332, 0x3fc3_fffd), (0x3eb3_3333, 0x3fc4_0000), (0x3eb3_3334, 0x3fc4_0002)] {
        assert_eq!(moment_of_inertia(25.0, f(radius)).to_bits(), moi, "radius {radius:08x}");
    }
}

#[test]
fn chassis_3module_upright() {
    let n = 0x8000_0000;
    check(&Car {
        tf: ([0x4150_0000, 0x418f_f921, 0xc2f6_0000], [0, 0, 0, 0x3f80_0000]),
        com: [0, 0x3ea3_3334, 0xbc03_126f],
        wheel_rot: [n, n, n, 0x3f80_0000],
        wheels: [
            ([0xbf4a_3d71, 0x3ef5_c28f, 0x3fe5_3f7d], [0xbf4a_3d70, 0xbcd7_0c00, 0x3fe6_45c0], [0xbf4a_3d70, 0xbec0_a3f3, 0x3fe6_45c0]),
            ([0x3f4a_3d71, 0x3ef5_c28f, 0x3fe4_bc6c], [0x3f4a_3d70, 0xbcd7_0c00, 0x3fe5_c2c0], [0x3f4a_3d70, 0xbec0_a3f3, 0x3fe5_c2c0]),
            ([0xbf4a_3d71, 0x3ef5_c28f, 0xbf9a_5e33], [0xbf4a_3d70, 0xbcd7_0c00, 0xbf99_5800], [0xbf4a_3d70, 0xbec0_a3f3, 0xbf99_5800]),
            ([0x3f4a_3d71, 0x3ef5_c28f, 0xbf9a_5e35], [0x3f4a_3d70, 0xbcd7_0c00, 0xbf99_5800], [0x3f4a_3d70, 0xbec0_a3f3, 0xbf99_5800]),
        ],
    });
}

#[test]
fn chassis_2module_turned() {
    check(&Car {
        tf: ([0xc220_0000, 0x423e_3011, 0xc220_0000], [0, 0x3f35_04f4, 0, 0x3f35_04f4]),
        com: [0xb240_c0c1, 0x3ee8_634d, 0x3dba_6462],
        wheel_rot: [0, 0, 0, 0x3f80_0000],
        wheels: [
            ([0xbf4a_3d71, 0x3ef5_c28f, 0x3f86_6666], [0xbf4a_3d84, 0xbe25_4200, 0x3f75_8040], [0xbf4a_3d84, 0xbf02_ea1a, 0x3f75_8040]),
            ([0x3f4a_3d71, 0x3ef5_c28f, 0x3f86_6666], [0x3f4a_3d80, 0xbe25_4200, 0x3f75_8044], [0x3f4a_3d80, 0xbf02_ea1a, 0x3f75_8044]),
            ([0xbf4a_3d71, 0x3ef5_c28f, 0xbf86_6666], [0xbf4a_3d80, 0xbe25_4200, 0xbf92_0ca2], [0xbf4a_3d80, 0xbf02_ea1a, 0xbf92_0ca2]),
            ([0x3f4a_3d71, 0x3ef5_c28f, 0xbf86_6666], [0x3f4a_3d84, 0xbe25_4200, 0xbf92_0ca0], [0x3f4a_3d84, 0xbf02_ea1a, 0xbf92_0ca0]),
        ],
    });
}

//! Mortar fire math (`vehicle::ballista::mortar`) against vanilla's recorded values.

use rsf_physics::{Vec3, v3};

use super::ballista_fixture::Bal;
use crate::math::unity as u;
use crate::rand::UnityRandom;
use crate::vehicle::ballista::mortar::{calculate_desired_launch_velocity, lateral_curve};

fn bits(v: [u32; 3]) -> Vec3 {
    v3(f32::from_bits(v[0]), f32::from_bits(v[1]), f32::from_bits(v[2]))
}

/// Vanilla's records of one mortar shot (botfarm repro, 26139947, mortar.entity curves): its
/// pitch, spread draws, launch speed and lateral curve, bit for bit.
#[test]
fn a_mortar_shot_matches_vanillas_probes() {
    let t = f32::from_bits(0x3f2b_2193);
    let curve = |k: &[[f32; 4]]| crate::math::curve::evaluate(k, t);
    let n = curve(&[[0.0, 1.0, 0.0, 4.0], [1.0, 5.0, 4.0, 0.0]]);
    let mut g = UnityRandom::from_state([3_042_893_799, 231_435_817, 1_935_721_647, 3_785_520_997]);
    let x = g.range(0.0 - n, n) * curve(&[[0.0, 1.0, 0.0, 2.0], [1.0, 3.0, 2.0, 0.0]]);
    let y = g.range(0.0 - n, n) * curve(&[[0.0, 1.0, 0.0, 9.0], [1.0, 10.0, 9.0, 0.0]]);
    assert_eq!((x.to_bits(), y.to_bits()), (0xbcc2_8c2c, 0x40f9_768e), "GetRandomFireOffset");

    let b = Bal::new();
    let from = bits([0xc380_87c9, 0x4099_52a3, 0x43dd_c1e6]);
    let target = bits([0xc39b_8dda, 0x4081_5e2f, 0x4412_7f77]);
    let fwd = bits([0xbf06_4c10, 0x3f1e_6511, 0x3f15_b458]);
    let speed = calculate_desired_launch_velocity(b.h.sim.world(), from, target, fwd, Vec3::ZERO, 0.5);
    assert_eq!(speed.to_bits(), 0x41dd_2308, "CalculateDesiredLaunchVelocity");

    let dist = crate::math::mathf::lerp_exact(35.0, 200.0, t);
    let (accel, duration) = lateral_curve(fwd, x, speed, || dist).unwrap();
    assert_eq!(duration.to_bits(), 0x40d6_1c61, "StartLateralCurve duration");
    assert_eq!([accel.x.to_bits(), accel.y.to_bits(), accel.z.to_bits()], [0xba4f_05f4, 0, 0xba39_b77d]);
}

#[test]
fn desired_launch_velocity_table() {
    let b = Bal::new();
    let w = b.h.sim.world();
    let up45 = u::normalized_v(v3(0.0, 1.0, 1.0));
    let v = |target: Vec3, aim: Vec3, init: Vec3, g: f32| calculate_desired_launch_velocity(w, Vec3::ZERO, target, aim, init, g);
    let level = v(v3(0.0, 0.0, 100.0), up45, Vec3::ZERO, 0.5);
    assert!((level - (100.0f32 * 9.81 * 0.5).sqrt()).abs() < 1e-3, "45° range formula: {level}");
    let near = |a: f32| (a - level).abs() < 1e-4;
    assert!(near(v(v3(0.0, 0.0, 100.0), up45 * 3.0, Vec3::ZERO, 0.5)), "the aim is normalised");
    assert!(near(v(v3(0.0, 0.0, 100.0), up45, up45 * 20.0, 0.5)), "initial velocity along the aim");
    assert_eq!(v(v3(0.0, 200.0, 100.0), up45, Vec3::ZERO, 0.5), 0.0, "above the aim line: unreachable");
    assert_eq!(v(v3(0.0, 5.0, 0.0), up45, Vec3::ZERO, 0.5), 0.0, "no horizontal distance");
    assert_eq!(v(v3(0.0, 0.0, 100.0), v3(0.0, 1.0, 0.0), Vec3::ZERO, 0.5), 0.0, "straight up");
    let flat = v(v3(0.0, -20.0, 100.0), v3(0.0, 0.0, 1.0), Vec3::ZERO, 1.0);
    assert!((flat - 100.0 / (2.0f32 * 20.0 / 9.81).sqrt()).abs() < 1e-2, "level shot down a 20 m drop: {flat}");
}

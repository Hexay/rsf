//! `unity::builtins` / `unity::vector2` / the new `mathf` members: against the oracle rows
//! (`unity_math_cal.json`) where an op covers them, else hand cases from the decompile.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::mathf;
use rsf_unity::unity::structs::{bounds, vec2};
use rsf_unity::unity::{builtins as b, vector2 as v2};

#[derive(serde::Deserialize)]
struct Cal {
    ops: BTreeMap<String, Vec<Vec<i32>>>,
}

fn rows(op: &str) -> Vec<Vec<f32>> {
    let cal: Cal = serde_json::from_str(include_str!("../src/unity_math_cal.json")).unwrap();
    let rows: Vec<Vec<f32>> = cal.ops[op].iter().map(|r| r.iter().map(|&i| f32::from_bits(i as u32)).collect()).collect();
    assert!(!rows.is_empty(), "{op}: no oracle rows");
    rows
}

fn bits(xs: &[f32]) -> Vec<u32> {
    xs.iter().map(|x| x.to_bits()).collect()
}

fn qs(q: Quat) -> [f32; 4] {
    [q.x, q.y, q.z, q.w]
}

fn vs(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

#[test]
fn euler_from_three_floats_matches_the_oracle() {
    for r in rows("euler_xyz") {
        assert_eq!(bits(&qs(b::euler3(r[0], r[1], r[2]))), bits(&r[3..7]), "{r:?}");
    }
}

#[test]
fn look_rotation_without_up_matches_the_up_rows() {
    let mut n = 0;
    for r in rows("look_rotation").into_iter().filter(|r| r[3..6] == [0.0, 1.0, 0.0]) {
        assert_eq!(bits(&qs(b::look_rotation_fwd(v3(r[0], r[1], r[2])))), bits(&r[6..10]), "{r:?}");
        n += 1;
    }
    assert!(n > 100, "{n} rows with up = Vector3.up");
}

#[test]
fn inequality_is_not_equality() {
    for r in rows("v_eq") {
        assert_eq!(b::ne_v(v3(r[0], r[1], r[2]), v3(r[3], r[4], r[5])), r[6] == 0.0, "{r:?}");
    }
}

#[test]
fn float_times_vector_is_vector_times_float() {
    // v_ops: x, y, d → … x * d at outputs 6..9
    for r in rows("v_ops") {
        assert_eq!(bits(&vs(b::scale_fv(r[6], v3(r[0], r[1], r[2])))), bits(&r[13..16]), "{r:?}");
    }
}

#[test]
fn vector2_normalized_matches_the_oracle() {
    for r in rows("v2_normalized") {
        let n = v2::normalized2(vec2(r[0], r[1]));
        assert_eq!(bits(&[n.x, n.y]), bits(&r[2..4]), "{r:?}");
    }
}

#[test]
fn constants_and_negation() {
    assert_eq!(b::identity(), Quat::IDENTITY);
    assert_eq!((b::forward(), b::back(), b::down()), (v3(0.0, 0.0, 1.0), v3(0.0, 0.0, -1.0), v3(0.0, -1.0, 0.0)));
    assert_eq!((b::left(), b::right(), b::one()), (v3(-1.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(1.0, 1.0, 1.0)));
    assert_eq!(b::neg_v(Vec3::ZERO).x.to_bits(), (-0.0f32).to_bits());
    assert_eq!(v2::neg2(vec2(0.0, 2.0)).x.to_bits(), (-0.0f32).to_bits());
    assert_eq!(b::scale_vv(v3(1.0, 2.0, 3.0), v3(2.0, 0.5, -1.0)), v3(2.0, 1.0, -3.0));
}

#[test]
fn min_max_keep_mathf_nan_order() {
    // Mathf.Min(a, b) = a < b ? a : b: a NaN `a` loses, a NaN `b` wins
    let m = b::min_v(v3(f32::NAN, 1.0, 1.0), v3(0.0, f32::NAN, 2.0));
    assert!(m.x == 0.0 && m.y.is_nan() && m.z == 1.0);
}

#[test]
fn encapsulate_grows_to_the_point() {
    let mut x = bounds(Vec3::ZERO, v3(2.0, 2.0, 2.0));
    b::bounds_encapsulate(&mut x, v3(3.0, 0.0, 0.0));
    assert_eq!((x.center, x.extents), (v3(1.0, 0.0, 0.0), v3(2.0, 1.0, 1.0)));
    b::bounds_encapsulate_b(&mut x, bounds(v3(0.0, 0.0, -4.0), v3(2.0, 2.0, 2.0)));
    assert_eq!((x.center, x.extents), (v3(1.0, 0.0, -2.0), v3(2.0, 1.0, 3.0)));
}

#[test]
fn vector2_ops() {
    let (a, c) = (vec2(3.0, 4.0), vec2(1.0, 2.0));
    assert_eq!((v2::magnitude2(a), v2::sqr_magnitude2(a), v2::dot2(a, c)), (5.0, 25.0, 11.0));
    assert_eq!(v2::distance2(a, c), 8.0f32.sqrt());
    assert_eq!((v2::add2(a, c), v2::sub2(a, c), v2::scale2(a, 2.0), v2::scale2_f(2.0, a)), (vec2(4.0, 6.0), vec2(2.0, 2.0), vec2(6.0, 8.0), vec2(6.0, 8.0)));
    assert_eq!((v2::div2_f(a, 2.0), v2::div2(a, c), v2::lerp2(a, c, 2.0)), (vec2(1.5, 2.0), vec2(3.0, 2.0), c));
    assert!(v2::eq2(a, vec2(3.0, 4.000001)) && v2::ne2(a, c));
}

#[test]
fn mathf_members() {
    assert_eq!((mathf::sqrt(2.0), mathf::floor(-1.5), mathf::ceil(-1.5)), (2.0f32.sqrt(), -2.0, -1.0));
    assert_eq!(mathf::atan2(1.0, 1.0), std::f32::consts::FRAC_PI_4);
    assert_eq!(mathf::abs_i(-3), 3);
    assert!(std::panic::catch_unwind(|| mathf::abs_i(i32::MIN)).is_err());
}

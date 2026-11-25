//! `unity::structs` (Vector2/Ray/Bounds managed members) on hand cases from the decompile.
#![allow(clippy::unwrap_used)]

use rsf_physics::{Vec3, v3};
use rsf_unity::unity::structs::*;

#[test]
fn ray_normalizes_and_steps() {
    let r = ray(v3(1.0, 2.0, 3.0), v3(0.0, 3.0, 4.0));
    assert_eq!(r.direction, v3(0.0, 0.6, 0.8));
    // Normalize zeroes at or below 1e-5
    assert_eq!(ray(Vec3::ZERO, v3(0.0, 1e-5, 0.0)).direction, Vec3::ZERO);
    assert_eq!(ray_get_point(r, 10.0), v3(1.0, 8.0, 11.0));
    let mut s = r;
    set_ray_direction(&mut s, v3(0.0, 0.0, -2.0));
    assert_eq!(ray_direction(s), v3(0.0, 0.0, -1.0));
}

#[test]
fn bounds_members() {
    let mut b = bounds(v3(1.0, 1.0, 1.0), v3(2.0, 4.0, 6.0));
    assert_eq!((bounds_min(b), bounds_max(b), bounds_size(b)), (v3(0.0, -1.0, -2.0), v3(2.0, 3.0, 4.0), v3(2.0, 4.0, 6.0)));
    bounds_expand(&mut b, 2.0);
    assert_eq!(b.extents, v3(2.0, 3.0, 4.0));
    bounds_expand_v(&mut b, v3(2.0, 0.0, -2.0));
    assert_eq!(b.extents, v3(3.0, 3.0, 3.0));
    bounds_set_min_max(&mut b, v3(-1.0, -1.0, -1.0), v3(3.0, 1.0, 1.0));
    assert_eq!((b.center, b.extents), (v3(1.0, 0.0, 0.0), v3(2.0, 1.0, 1.0)));
    assert!(bounds_intersects(b, bounds(v3(3.0, 0.0, 0.0), Vec3::ZERO)));
    assert!(!bounds_intersects(b, bounds(v3(3.5, 0.0, 0.0), v3(0.5, 0.5, 0.5))));
    assert!(!bounds_intersects(b, bounds(v3(f32::NAN, 0.0, 0.0), Vec3::ZERO)));
}

#[test]
fn set_min_max_rounds_the_half_extent_once() {
    // (max - min) in double, halved, then one f32 rounding: 1 - 2^-24 below 1 survives as half
    let (lo, hi) = (0.0f32, 16_777_215.0f32);
    let mut b = Bounds::ZERO;
    bounds_set_min_max(&mut b, v3(lo, 0.0, 0.0), v3(hi, 0.0, 0.0));
    assert_eq!(b.extents.x, 8_388_607.5);
    assert_eq!(b.center.x, 8_388_607.5);
}

#[test]
fn vector2_conversions() {
    assert_eq!(vec2_from_v3(v3(1.0, 2.0, 3.0)), vec2(1.0, 2.0));
    assert_eq!(v3_from_vec2(vec2(1.0, 2.0)), v3(1.0, 2.0, 0.0));
}

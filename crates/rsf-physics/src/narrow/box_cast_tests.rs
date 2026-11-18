use super::*;
use crate::math::{Quat, v3};

const DOWN: Vec3 = v3(0.0, -1.0, 0.0);
const HALF: Vec3 = v3(0.5, 0.5, 0.5);

fn sat(tri: [Vec3; 3], dir: Vec3, dist: f32) -> Option<f32> {
    let motion = dir * dist;
    let one_over = v3(1.0 / motion.x, 1.0 / motion.y, 1.0 / motion.z);
    tri_box_sweep_sat(&tri, HALF, motion, one_over, 1.0, true).map(|f| f * dist)
}

/// Up-facing floor triangle at height `y` (box space: box centred at the origin).
fn floor(y: f32) -> [Vec3; 3] {
    [v3(-2.0, y, -2.0), v3(-2.0, y, 2.0), v3(2.0, y, -2.0)]
}

#[test]
fn sat_face_hit_cull_and_initial_overlap() {
    assert_eq!(sat(floor(-5.0), DOWN, 10.0), Some(4.5));
    assert_eq!(sat(floor(-5.0), DOWN, 4.0), None);
    let [a, b, c] = floor(-5.0);
    assert_eq!(sat([a, c, b], DOWN, 10.0), None, "back face");
    assert_eq!(sat(floor(-0.2), DOWN, 10.0), Some(0.0));
    assert_eq!(sat(floor(-5.0).map(|v| v + v3(10.0, 0.0, 0.0)), DOWN, 10.0), None, "beside");
}

#[test]
fn sat_on_a_slanted_path() {
    // The box drops 2.5 to the plane while moving 2.5 along x, onto the triangle's apex at x = 2.
    let tri = [v3(2.0, -3.0, 0.0), v3(6.0, -3.0, 4.0), v3(6.0, -3.0, -4.0)];
    let dir = v3(1.0, -1.0, 0.0) * (1.0 / 2f32.sqrt());
    let t = sat(tri, dir, 20.0).unwrap_or(f32::NAN);
    let expected = 2.5 * 2f32.sqrt();
    assert!((t - expected).abs() < 1e-4, "{t} vs {expected}");
}

#[test]
fn convex_box_onto_box_sphere_and_capsule() {
    let obb = Obb { center: v3(0.0, 10.0, 0.0), rotation: Quat::IDENTITY, half: HALF };
    let target = Obb { center: Vec3::ZERO, rotation: crate::math::unity::euler(0.0, 30.0, 0.0), half: Vec3::ONE };
    let hit = |s: Swept| match s {
        Swept::Hit(t, n, _) => Some((t, n)),
        _ => None,
    };
    let (t, n) = hit(cast_box_convex(&obb, DOWN, 100.0, &target, 0.0)).unwrap_or_default();
    assert!((t - 8.5).abs() < 1e-4 && (n.y - 1.0).abs() < 1e-3, "{t} {n:?}");
    let (t, _) = hit(cast_box_convex(&obb, DOWN, 100.0, &Vec3::ZERO, 2.0)).unwrap_or_default();
    assert!((t - 7.5).abs() < 1e-4, "{t}");
    let seg = [v3(-3.0, 0.0, 0.0), v3(3.0, 0.0, 0.0)];
    let (t, _) = hit(cast_box_convex(&obb, DOWN, 100.0, &seg, 1.0)).unwrap_or_default();
    assert!((t - 8.5).abs() < 1e-4, "{t}");
    assert_eq!(cast_box_convex(&obb, DOWN, 8.0, &target, 0.0), Swept::Miss);
    let start = Obb { center: v3(0.0, 1.2, 0.0), ..obb };
    assert_eq!(cast_box_convex(&start, DOWN, 100.0, &target, 0.0), Swept::Overlap);
}

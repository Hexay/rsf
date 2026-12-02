use rsf_server::entity::valid_bounds::*;
use rsf_server::math::Vec3;
use rsf_server::truth::world_bounds::ValidBoundsData;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

/// validbounds.2000.2026.json's values.
fn scene() -> ValidBoundsData {
    ValidBoundsData { world_bounds: Some((rsf_physics::v3(0.0, 0.0, 0.0), rsf_physics::v3(4000.0, 4000.0, 4000.0))), tutorial_bounds_size: 400.0 }
}

#[test]
fn margin_is_one_world_size_past_each_edge() {
    assert!(inside(2000.0, None, v(712.0, 4.6, -651.0)));
    assert!(inside(2000.0, None, v(-2999.0, 0.0, 2999.0)));
    assert!(!inside(2000.0, None, v(-3001.0, 0.0, 0.0)));
    assert!(!inside(2000.0, None, v(0.0, 0.0, 3001.0)));
    assert!(!inside(2000.0, None, v(1.0e30, 976.0, -1535.0)));
    assert!(!inside(2000.0, None, v(0.0, -501.0, 0.0)));
    assert!(!inside(2000.0, None, v(f32::NAN, 0.0, 0.0)));
}

#[test]
fn world_bounds_cap_height_and_tutorial_widens_the_margin() {
    let vb = scene();
    assert!(inside(2000.0, Some(&vb), v(0.0, 4000.0, 0.0)));
    assert!(!inside(2000.0, Some(&vb), v(0.0, 4000.5, 0.0)));
    assert!(!inside(2000.0, Some(&vb), v(-3200.0, 0.0, 0.0)));
    assert!(inside_outer(2000.0, Some(&vb), v(-3200.0, 0.0, 0.0)));
    assert!(!inside_outer(2000.0, Some(&vb), v(-3401.0, 0.0, 0.0)));
    let b = world_bounds(&vb, true).unwrap();
    assert_eq!((b.extents.x, b.extents.y, b.extents.z), (4400.0, 4000.0, 4400.0));
}

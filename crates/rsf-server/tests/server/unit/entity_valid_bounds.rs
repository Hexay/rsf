use rsf_server::entity::valid_bounds::*;
use rsf_server::math::Vec3;

#[test]
fn margin_is_one_world_size_past_each_edge() {
    let v = |x, y, z| Vec3 { x, y, z };
    assert!(inside(2000.0, v(712.0, 4.6, -651.0)));
    assert!(inside(2000.0, v(-2999.0, 0.0, 2999.0)));
    assert!(!inside(2000.0, v(-3001.0, 0.0, 0.0)));
    assert!(!inside(2000.0, v(0.0, 0.0, 3001.0)));
    assert!(!inside(2000.0, v(1.0e30, 976.0, -1535.0)));
    assert!(!inside(2000.0, v(0.0, -501.0, 0.0)));
    assert!(!inside(2000.0, v(f32::NAN, 0.0, 0.0)));
}

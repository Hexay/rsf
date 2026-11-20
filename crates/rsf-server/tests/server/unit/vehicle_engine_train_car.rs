use rsf_physics::v3;
use rsf_server::math::unity as u;

#[test]
fn bogie_yaw_is_clockwise_from_above() {
    let (fwd, up) = (v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0));
    assert!((u::signed_angle_v(fwd, v3(1.0, 0.0, 0.0), up) - 90.0).abs() < 1e-4);
    assert!((u::signed_angle_v(fwd, v3(-1.0, 0.0, 0.0), up) + 90.0).abs() < 1e-4);
    assert_eq!(u::signed_angle_v(fwd, fwd, up), 0.0);
}

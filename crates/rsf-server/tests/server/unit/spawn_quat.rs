use rsf_server::math::Vec3;
use rsf_server::spawn::quat::*;

fn close(a: Vec3, b: Vec3) -> bool {
    (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3 && (a.z - b.z).abs() < 1e-3
}

#[test]
fn euler_round_trips_and_matches_forward() {
    let e = Vec3::new(30.0, 120.0, 45.0);
    let q = Quat::euler(e);
    assert!(close(q.to_euler(), e), "{:?}", q.to_euler());
    assert!(close(q * FORWARD, Vec3::forward_from_euler(e)));
}

#[test]
fn look_rotation_forced_up_keeps_up() {
    let n = normalize(Vec3::new(0.2, 1.0, -0.1));
    let q = Quat::look_rotation_forced_up(Quat::euler(Vec3::new(0.0, 70.0, 0.0)) * FORWARD, n);
    assert!(close(q * UP, n));
    assert!(dot(q * FORWARD, n).abs() < 1e-4);
    assert!(close(Quat::look_rotation(UP, UP) * FORWARD, UP));
}

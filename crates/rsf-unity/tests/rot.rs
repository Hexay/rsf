use rsf_unity::unity::builtins::euler3 as euler;
use rsf_physics::{Vec3, v3};
use rsf_unity::rot::*;

#[test]
fn euler_angles_invert_quaternion_euler() {
    for (x, y, z) in [(10.0, 20.0, 30.0), (0.0, 270.0, 0.0), (350.0, 45.0, 5.0)] {
        let e = euler_angles(euler(x, y, z));
        let back = euler(e.x, e.y, e.z).rotate(v3(0.3, 0.5, 0.7));
        let want = euler(x, y, z).rotate(v3(0.3, 0.5, 0.7));
        assert!((back - want).length() < 1e-4, "{e:?}");
    }
}

#[test]
fn look_rotation_points_z_along_forward() {
    let f = normalize(v3(1.0, 0.2, -0.5));
    let q = look_rotation(f, Vec3::UP);
    assert!((q.rotate(v3(0.0, 0.0, 1.0)) - f).length() < 1e-5);
}

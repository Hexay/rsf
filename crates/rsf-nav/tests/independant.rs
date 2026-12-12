//! IndependantNavmesh transforms: static navmesh passes through, a moving one maps via the matrices.

use rsf_nav::independant::{Independant, Matrix, ensure_new_navmesh, multiply_point_3x4};
use rsf_nav::navigation::NavLog;

struct Log;

impl NavLog for Log {
    fn log(&self, _m: &str) {}
    fn log_warning(&self, _m: &str) {}
}

const ID: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn translate(x: f32) -> Matrix {
    let mut m = ID;
    m[0][3] = x;
    m
}

#[test]
fn point_transforms() {
    assert_eq!(multiply_point_3x4(&translate(2.0), [1.0, 1.0, 1.0]), [3.0, 1.0, 1.0]);
    let mut n = Independant {
        can_move: false,
        build_time_transform: ID,
        build_time_inverse: ID,
        world_to_local: translate(-10.0),
        local_to_world: translate(10.0),
    };
    assert_eq!(n.point_world_to_nav(&Log, false, [11.0, 0.0, 0.0]), [11.0, 0.0, 0.0]);
    n.can_move = true;
    assert_eq!(n.point_world_to_nav(&Log, false, [11.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    assert_eq!(n.point_nav_to_world(&Log, false, [1.0, 0.0, 0.0]), [11.0, 0.0, 0.0]);
    assert_eq!(n.direction_nav_to_world(&Log, false, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    // Old navmesh: everything passes through.
    assert_eq!(n.point_world_to_nav(&Log, true, [11.0, 0.0, 0.0]), [11.0, 0.0, 0.0]);
    assert!(!ensure_new_navmesh(&Log, true));
}

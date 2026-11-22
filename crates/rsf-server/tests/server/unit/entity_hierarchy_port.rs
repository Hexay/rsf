use bevy_ecs::prelude::*;
use rsf_physics::v3;
use rsf_server::entity::hierarchy_port::*;
use rsf_server::entity::{PositionDirty, Transform};

#[test]
fn compare_pos_flags_axes_whose_squared_step_reaches_epsilon() {
    let eps = 9.999_999_4e-11;
    assert_eq!(compare_pos(v3(0.0, 0.0, 0.0), v3(1e-5, 0.0, 2.0), eps), axis::X | axis::Z);
    assert_eq!(compare_pos(v3(0.0, 0.0, 0.0), v3(9e-6, 9e-6, 0.0), eps), axis::NONE);
}

#[test]
fn has_moved_in_ls_compares_once_per_frame() {
    let mut w = World::new();
    let e = w.spawn(Transform::default()).id();
    // vanilla's `oldPosLS = Vector3.negativeInfinity`: the first ask moves on every axis
    let all = axis::X | axis::Y | axis::Z;
    assert_eq!(has_moved_in_ls(&mut w, e, 1), all);
    w.get_mut::<Transform>(e).unwrap().position.y = 3.0;
    assert_eq!(has_moved_in_ls(&mut w, e, 1), all, "same frame: cached");
    assert_eq!(has_moved_in_ls(&mut w, e, 2), axis::Y);
    assert_eq!(has_moved_in_ls(&mut w, e, 3), axis::NONE);
}

#[test]
fn set_server_position_marks_changed_only_on_a_move() {
    let mut w = World::new();
    let e = w.spawn(Transform::default()).id();
    set_server_position(&mut w, e, v3(0.0, 0.0, 0.0));
    assert!(w.get::<PositionDirty>(e).is_none());
    set_server_position(&mut w, e, v3(1.0, 0.0, 0.0));
    assert!(w.get::<PositionDirty>(e).is_some());
}

#[test]
fn has_child_walks_up_from_the_child() {
    let mut w = World::new();
    let a = w.spawn_empty().id();
    let b = w.spawn_empty().id();
    assert!(has_child(&w, a, a));
    assert!(!has_child(&w, a, b));
}

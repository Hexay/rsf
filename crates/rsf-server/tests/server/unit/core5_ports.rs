//! Unit tests of the round-5 core breadth ports: `world::terrain_maps_port`,
//! `entity::{input_state_port, scriptable_port}`.

use rsf_physics::v3;
use rsf_physics::vanilla::Bounds;
use rsf_server::entity::input_state_port::{InputMessage, InputState};
use rsf_server::entity::scriptable_port as so;
use rsf_server::world::terrain_maps_port as tm;

#[test]
fn byte_map_round_trips_big_endian() {
    for bytes in [1, 2, 3, 4] {
        let mut m = tm::ByteMap::new(4, bytes);
        let v = 0x0102_0304u32 & if bytes == 4 { u32::MAX } else { (1u32 << (8 * bytes)) - 1 };
        m.set_item(2, 3, v);
        assert_eq!(m.get_item(2, 3), v);
        assert_eq!(m.get_item(3, 3), 0);
    }
    assert_eq!(tm::ByteMap::new(4, 1).get_size(), 4);
}

#[test]
fn placement_map_disabled_never_blocks() {
    let mut m = tm::PlacementMap { is_enabled: false, res: 2, src: vec![true; 4] };
    assert!(!m.get_blocked_at(1, 1));
    m.is_enabled = true;
    assert!(m.get_blocked(0.9, 0.9));
}

#[test]
fn water_height01_lerps_and_clamps_far_texel() {
    let src = [0i16, 32767, 0, 32767];
    let mid = tm::water_height01(&src, 2, 0.5, 0.0);
    assert!((mid - 0.5).abs() < 1e-3);
    assert_eq!(tm::water_height01(&src, 2, 1.0, 1.0), tm::height01_at(&src, 2, 1, 1));
}

#[test]
fn edge_distance_and_tutorial_groups() {
    let b = Bounds { center: v3(0.0, 0.0, 0.0), extents: v3(10.0, 10.0, 10.0) };
    assert_eq!(tm::bounds_inner_dist_to_edge_2d(&b, v3(7.0, 0.0, -2.0)), 3.0);
    assert_eq!(tm::dist_to_world_edge_2d(&b, None, false, v3(0.0, 0.0, 0.0)), -1.0);
    assert!(tm::is_tutorial_network_group(100) && !tm::is_tutorial_network_group(1000));
    assert_eq!(tm::test_dist(true, Some(150), || 5.0), f32::MAX);
    assert_eq!(tm::test_dist(true, Some(2), || 5.0), 5.0);
    assert!(tm::is_on_deep_sea_portal_side(1, &b) && !tm::is_on_deep_sea_portal_side(0, &b));
}

#[test]
fn input_flip_and_swallow() {
    let mut s = InputState::default();
    s.flip(&InputMessage { buttons: 2, ..Default::default() });
    assert!(s.was_just_pressed(2));
    s.swallow_button(2);
    assert!(!s.is_down(2) && !s.is_any_down());
    s.flip(&InputMessage { buttons: 0, ..Default::default() });
    assert!(s.was_just_released(2));
}

#[test]
fn scriptable_objects_compare_by_filename_id() {
    let (a, b) = (so::ScriptableRef { filename_string_id: 7 }, so::ScriptableRef { filename_string_id: 7 });
    assert!(so::op_equality(Some(&a), Some(&b)));
    assert!(so::op_equality(None, None) && so::op_inequality(Some(&a), None));
    assert!(!so::equals(&a, None));
}

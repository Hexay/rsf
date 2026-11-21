use rsf_physics::v3;
use rsf_server::events::cargo::harbor_proximity_port::*;

#[test]
fn path_length_caches_and_progress_walks_segments() {
    let nodes = [v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(10.0, 0.0, 10.0)];
    let mut cached = None;
    assert_eq!(get_path_length(&nodes, &mut cached), 20.0);
    assert_eq!(cached, Some(20.0));
    // behind the first node: 0; on the second segment: first length + distance from its start
    assert_eq!(get_path_progress(&nodes, &mut cached, v3(-5.0, 0.0, 0.0)), 0.0);
    let p = get_path_progress(&nodes, &mut cached, v3(12.0, 0.0, 5.0));
    assert!((p - (10.0 + 29f32.sqrt())).abs() < 1e-4, "{p}");
    assert_eq!(get_path_length(&[v3(1.0, 2.0, 3.0)], &mut None), 0.0);
}

#[test]
fn toggle_mode_moves_towards_the_curve() {
    let mut m = MoveToMake {
        animation: vec![[0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0]],
        use_toggle_mode: true,
        toggle_speed: 1.0,
        maximum: (v3(10.0, 0.0, 0.0), rsf_physics::Quat::IDENTITY),
        minimum: (v3(0.0, 0.0, 0.0), rsf_physics::Quat::IDENTITY),
        ..Default::default()
    };
    let (_, p) = m.evaluate_position_rotation(1.0, 0.25);
    assert_eq!((m.toggle_state, p.x), (0.25, 2.5));
}

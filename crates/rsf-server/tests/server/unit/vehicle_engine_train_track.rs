use rsf_server::vehicle::engine::train_track::*;
use crate::truth::trains::{Link, Spline};
use rsf_physics::{Vec3, v3};
use rsf_server::math::unity::transform;
use rsf_server::truth::trains::{SplineData, TrainTracks};

/// A straight 10 m spline along +z, LUT points every 0.5 m.
fn straight() -> SplineData {
    let mut lut = vec![Vec::new(); 11];
    for k in 0..=20 {
        let d = k as f32 * 0.5;
        lut[d.floor() as usize].push((d, v3(0.0, 0.0, d)));
    }
    SplineData { length: 10.0, start: Vec3::ZERO, end: v3(0.0, 0.0, 10.0), start_tangent: v3(0.0, 0.0, 1.0), end_tangent: v3(0.0, 0.0, 1.0), lut }
}

fn track(next: Vec<Link>, prev: Vec<Link>) -> Spline {
    let chain = vec![transform::local(Vec3::ZERO, rsf_physics::Quat::IDENTITY)];
    Spline { path: String::new(), data: 0, data_index: 0, chain, rotation: rsf_physics::Quat::IDENTITY, local_scale: Vec3::ONE, next, prev, straightest_next: 0, straightest_prev: 0, is_station: false, above_ground_spawn: false }
}

#[test]
fn lut_lerps_between_points() {
    let (p, t) = point_and_tangent(&straight(), 3.25);
    assert_eq!((p.z, t.z), (3.25, 1.0));
    assert_eq!(point_and_tangent(&straight(), 12.0).0.z, 10.0);
}

#[test]
fn walk_crosses_a_reversed_connection() {
    let a = track(vec![Link { track: 1, reverse: true }], vec![]);
    let b = track(vec![Link { track: 0, reverse: true }], vec![]);
    let t = TrainTracks { splines: vec![a, b], datas: vec![straight()], ..Default::default() };
    let m = move_along(&t, 0, 8.0, v3(0.0, 0.0, 1.0), 3.0, Default::default());
    assert_eq!((m.spline, m.dist, m.at_end_of_line), (1, 9.0, false));
    let back = move_along(&t, 0, 2.0, v3(0.0, 0.0, 1.0), -3.0, Default::default());
    assert!(back.at_end_of_line && back.dist == 0.0);
    assert_eq!(find_track_near(&t, v3(0.2, 0.0, 4.0), 15.0).map(|f| f.1), Some(4.0));
}

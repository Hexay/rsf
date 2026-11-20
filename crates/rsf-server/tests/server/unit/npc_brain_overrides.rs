use rsf_ai::math::V3;

use rsf_server::npc::brain::data::Zone;
use rsf_server::npc::brain::overrides::*;
use crate::npc::brain::data::{CoverPoint, MovePoint};

#[test]
fn pose_follows_parent() {
    let local = Zone {
        move_points: vec![MovePoint { pos: [1.0, 0.0, 0.0], look_at: vec![[0.0, 0.0, 2.0]], active: true, ..Default::default() }],
        cover_points: vec![CoverPoint { pos: [0.0, 1.0, 0.0], forward: [0.0, 0.0, 1.0], cover_dot: 0.5, ..Default::default() }],
        ..Default::default()
    };
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let z = pose([10.0, 0.0, 0.0], [0.0, s, 0.0, s], &local);
    let near = |a: V3, b: V3| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
    assert!(near(z.move_points[0].pos, [10.0, 0.0, -1.0]));
    assert!(near(z.move_points[0].look_at[0], [12.0, 0.0, 0.0]));
    assert!(near(z.cover_points[0].pos, [10.0, 1.0, 0.0]));
    assert!(near(z.cover_points[0].forward, [1.0, 0.0, 0.0]));
}

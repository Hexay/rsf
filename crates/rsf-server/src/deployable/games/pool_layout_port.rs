//! `Pooltable` table layout: the rack, ball setup and the pockets/cushions (split from
//! pool_table_port for size). Breadth pass: unwired.

use super::pool_data_port::{Ball, Pocket, V2, Wall, v2};
use super::pool_physics_port::Engine;
use super::pool_table_port::{PoolTimer, PooltableHost, PooltableParams, PooltableState, cue_ball_start_position};

/// `RackRows`: ball ids per rack row, apex first.
pub const RACK_ROWS: [&[i32]; 5] = [&[1], &[9, 2], &[10, 8, 3], &[11, 4, 12, 5], &[13, 6, 14, 15, 7]];

/// port: Pooltable.BuildStartingLayout — the cue ball, then 1..=15 racked from x = 0.4.
#[crate::probe::hit]
pub fn build_starting_layout(p: &PooltableParams) -> Vec<(i32, V2)> {
    let mut list = vec![(0, cue_ball_start_position(p))];
    let spacing = (f64::from(p.ball_radius) * 2.0 + f64::from(0.01f32)) as f32;
    let row_x = spacing * 0.866;
    let row_y = spacing;
    let origin = v2(0.4, 0.0);
    let mut slots = [V2::ZERO; 16];
    for (i, row) in RACK_ROWS.iter().enumerate() {
        for (j, &id) in row.iter().enumerate() {
            let y = ((f64::from(j as f32) - f64::from((row.len() - 1) as f32) * 0.5) * f64::from(row_y)) as f32;
            slots[id as usize] = origin.add(v2(row_x * i as f32, y));
        }
    }
    list.extend((1..=15).map(|k| (k, slots[k as usize])));
    list
}

/// port: Pooltable.StandardPoolBallSetup — every ball at its rack spot; an update 0.1 s later.
#[crate::probe::hit]
pub fn standard_pool_ball_setup(s: &mut PooltableState, host: &mut dyn PooltableHost) {
    let layout = build_starting_layout(&s.params);
    // TODO(exact): vanilla null-derefs without an engine
    if let Some(e) = s.physics_engine.as_mut() {
        for (id, position) in layout {
            e.add_ball(Ball { id, position, velocity: V2::ZERO, radius: s.params.ball_radius, is_kinematic: false });
        }
    }
    host.invoke(PoolTimer::SendNetworkUpdateImmediate, 0.1);
}

/// port: Pooltable.ResetBallsToRack
#[crate::probe::hit]
pub fn reset_balls_to_rack(s: &mut PooltableState) {
    let layout = build_starting_layout(&s.params);
    let Some(e) = s.physics_engine.as_mut().filter(|e| e.is_ready()) else { return };
    for (id, pos) in layout {
        e.set_ball_is_kinematic(id, false);
        e.set_ball_position(id, pos);
    }
}

/// port: Pooltable.SetupTable — six pockets (corners, then the side middles), six cushions
/// leaving `mouthWidth` gaps.
#[crate::probe::hit]
pub fn setup_table(e: &mut Engine, p: &PooltableParams) {
    let hw = p.table_width / 2.0;
    let hh = p.table_height / 2.0;
    let m = p.mouth_width;
    let side = p.mouth_width * 0.8;
    for pos in [v2(-hw, -hh), v2(hw, -hh), v2(-hw, hh), v2(hw, hh), v2(0.0, -hh), v2(0.0, hh)] {
        e.add_pocket(Pocket { position: pos, radius: p.pocket_radius });
    }
    let walls = [
        (v2(-hw + m, -hh), v2(-side / 2.0, -hh), V2::UP),
        (v2(side / 2.0, -hh), v2(hw - m, -hh), V2::UP),
        (v2(-hw + m, hh), v2(-side / 2.0, hh), V2::DOWN),
        (v2(side / 2.0, hh), v2(hw - m, hh), V2::DOWN),
        (v2(-hw, -hh + m), v2(-hw, hh - m), V2::RIGHT),
        (v2(hw, -hh + m), v2(hw, hh - m), V2::LEFT),
    ];
    for (a, b, normal) in walls {
        e.add_wall(Wall { a, b, normal });
    }
}

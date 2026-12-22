use bevy_ecs::prelude::*;
use rsf_antihack::speed::{max_speed, rdc};
use rsf_antihack::{Config, MoveContext};
use rsf_server::entity::Transform;
use rsf_server::entity::antihack_speed::with_player_terms;
use rsf_server::entity::player_move::MoveScales;
use rsf_server::math::Vec3;

fn budget(y: f32, reduction: f32, drag: f32) -> f32 {
    let mut w = World::new();
    let scales = MoveScales { clothing_move_speed_reduction: reduction, ..Default::default() };
    let e = w.spawn((Transform { position: Vec3::new(0.0, y, 0.0), ..Default::default() }, scales)).id();
    let cfg = Config::default();
    let ctx = with_player_terms(&w, e, cfg.speedhack_water_threshold, drag, MoveContext::default());
    max_speed(&cfg, &ctx, rdc(&cfg, &ctx))
}

/// CalcSpeedHackSpeedJob on dry land: `Lerp(2.8 × (1 − clothing), 0, max(drag, clothing))`.
#[test]
fn drag_and_clothing_cut_the_budget() {
    assert_eq!(budget(50.0, 0.0, 0.0), 2.8);
    assert!((budget(50.0, 0.0, 0.5) - 1.4).abs() < 1e-6, "barbed wire");
    assert!((budget(50.0, 0.25, 0.0) - 2.8 * 0.75 * 0.75).abs() < 1e-6, "heavy clothes");
    assert!((budget(50.0, 0.25, 0.5) - 2.8 * 0.75 * 0.5).abs() < 1e-6, "the stronger of the two");
}

#[test]
fn the_dry_formula_stays_off_a_swimmer() {
    assert_eq!(budget(-1.5, 0.25, 0.5), 2.8);
}

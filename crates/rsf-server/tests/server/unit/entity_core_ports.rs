//! Unit tests of the breadth-pass core ports: `entity::{flags_port, entity_tree_port,
//! trigger_port}`, `vehicle::mountable_port`, `world::terrain_meta_port`,
//! `conn::server_mgr_port`, `physics::game_port`.

use bevy_ecs::prelude::*;
use rsf_physics::v3;
use rsf_server::base::flags::{self, BaseFlags};
use rsf_server::conn::server_mgr_port::*;
use rsf_server::entity::entity_tree_port::SpatialGrid;
use rsf_server::entity::flags_port::*;
use rsf_server::entity::trigger_port::*;
use rsf_server::vehicle::mountable_port::convert_vector;
use rsf_server::world::terrain_meta_port::{self as tm, TerrainMeta};

#[test]
fn has_any_flag_is_a_signed_compare() {
    let mut w = World::new();
    let e = w.spawn(BaseFlags(flags::ON | flags::RESERVED19)).id();
    assert!(has_any_flag(&w, e, flags::ON | flags::OPEN));
    assert!(!has_any_flag(&w, e, flags::RESERVED19), "the sign bit alone is negative");
    assert!(is_on(&w, e) && !is_open(&w, e) && !is_disabled(&w, e));
}

#[test]
fn convert_vector_wraps_each_component_once() {
    assert_eq!(convert_vector(v3(270.0, -190.0, 180.0)), v3(-90.0, 170.0, 180.0));
    assert_eq!(convert_vector(v3(600.0, 0.0, 0.0)).x, 240.0);
}

#[test]
fn terrain_margin_is_one_world_size_past_each_edge() {
    let t = TerrainMeta::new(4000.0);
    assert!(!tm::out_of_bounds(&t, v3(1999.0, 0.0, -1999.0)));
    assert!(tm::out_of_bounds(&t, v3(2001.0, 0.0, 0.0)));
    assert!(!tm::out_of_margin(&t, v3(5999.0, 0.0, 0.0)));
    assert!(tm::out_of_margin(&t, v3(6001.0, 0.0, 0.0)));
    assert_eq!(tm::inner_dist_to_edge_2d(&t, v3(0.0, 0.0, 5000.0)), 1000.0);
    assert_eq!(tm::center(&t), v3(0.0, 0.0, 0.0));
    assert_eq!(tm::normalize_z(&t, 0.0), 0.5);
}

#[test]
fn tutorial_bounds_are_the_ring_past_the_margin() {
    let t = TerrainMeta::new(4000.0);
    // max point = -2000 + 8000 + 400 = 6400; inner square ±6000
    assert!(!tm::is_point_within_tutorial_bounds(&t, v3(5999.0, 0.0, 0.0)));
    assert!(tm::is_point_within_tutorial_bounds(&t, v3(6001.0, 0.0, 0.0)));
}

#[test]
fn server_mgr_helpers() {
    assert!(!is_client_branch_allowed("release", "main"));
    assert!(is_client_branch_allowed("release", "staging"));
    assert!(is_client_branch_allowed("staging", "main"));
    assert_eq!(available_slots(10, 7, 4), -1);
    assert_eq!(gamemode_name(None), "rust");
    assert_eq!(gamemode_title(None), "Survival");
}

#[test]
fn spatial_grid_queries_cells_x_major_and_moves_members_only() {
    let mut w = World::new();
    let (a, b, c) = (w.spawn_empty().id(), w.spawn_empty().id(), w.spawn_empty().id());
    let mut g = SpatialGrid::default();
    g.add(a, 40.0, 0.0);
    g.add(b, 0.0, 40.0);
    g.add(c, 0.0, 0.0);
    assert_eq!(g.query(0.0, 0.0, 50.0, usize::MAX, |_| true), vec![c, b, a]);
    assert_eq!(g.query(0.0, 0.0, 50.0, 2, |_| true).len(), 2);
    g.move_to(a, -1000.0, 0.0);
    assert_eq!(g.query(0.0, 0.0, 50.0, usize::MAX, |_| true), vec![c, b]);
    let other = w.spawn_empty().id();
    g.move_to(other, 0.0, 0.0);
    assert!(!g.contains(other));
    assert_eq!(g.any(0.0, 0.0, 10.0, |e| e == c, |_| true), (false, true));
    assert!(g.remove(c) && !g.remove(c));
}

#[test]
fn trigger_enter_exit_tracks_both_sides_and_empties() {
    let mut w = World::new();
    let t = w.spawn(TriggerBase { interest_layers: 1 << 17, enabled: true, ..Default::default() }).id();
    let e = w.spawn_empty().id();
    let obj = |id| TriggerObject { id, layer: 17, entity: Some(e) };
    on_trigger_enter(&mut w, t, TriggerObject { id: 9, layer: 3, entity: Some(e) });
    assert!(!has_any_contents(&w, t), "layer outside interestLayers");
    on_trigger_enter(&mut w, t, obj(1));
    on_trigger_enter(&mut w, t, obj(2));
    assert!(has_any_entity_contents(&w, t));
    // EnterTrigger runs per object, LeaveTrigger once the entity's last object leaves (vanilla's)
    assert_eq!(w.get::<EntityTriggers>(e).unwrap().0, vec![t, t]);
    on_trigger_exit(&mut w, t, obj(1));
    assert_eq!(w.get::<EntityTriggers>(e).unwrap().0, vec![t, t], "another of its objects is still in");
    remove_from_triggers(&mut w, e);
    assert!(!has_any_contents(&w, t) && !has_any_entity_contents(&w, t));
    assert_eq!(w.get::<EntityTriggers>(e).unwrap().0, vec![t]);
}

#[test]
fn compare_entity_needs_both() {
    let mut w = World::new();
    let a = w.spawn_empty().id();
    assert!(rsf_server::physics::game_port::compare_entity(Some(a), Some(a)));
    assert!(!rsf_server::physics::game_port::compare_entity(None, None));
}

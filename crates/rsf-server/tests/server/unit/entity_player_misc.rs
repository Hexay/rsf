//! Decompile cases of the breadth-pass BasePlayer / PlayerInventory helpers (`entity::player_*`).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::entity::player_cleanup::{BotIds, reserve_bot_ids};
use rsf_server::entity::player_flags::{has_flags, pf};
use rsf_server::entity::player_inv_find::{is_birthday, month_day};
use rsf_proto::generated::global::ModelState;
use rsf_server::entity::player_misc::sanitize_player_name_string;
use rsf_server::entity::player_model::{equal, get_model_water_level};
use rsf_server::entity::player_move::{get_offset, is_swimming_factor, is_swimming_upright};
use rsf_server::sim::SimTime;

#[test]
fn has_player_flag_needs_every_bit() {
    let f = pf::SLEEPING | pf::IS_ADMIN;
    assert!(has_flags(f, pf::SLEEPING));
    assert!(has_flags(f, pf::SLEEPING | pf::IS_ADMIN));
    assert!(!has_flags(f, pf::SLEEPING | pf::WOUNDED));
    assert!(has_flags(pf::RAGDOLLING, pf::RAGDOLLING));
}

#[test]
fn swimming_bars_and_hysteresis() {
    assert!(is_swimming_factor(0.65));
    assert!(!is_swimming_factor(0.649));
    // 1.8 m upright: entering takes 1.17 m of water, staying 0.9 m
    assert!(!is_swimming_upright(0.6, 1.8, false));
    assert!(is_swimming_upright(0.6, 1.8, true));
    assert!(is_swimming_upright(0.65, 1.8, false));
    assert_eq!((get_model_water_level(0.66, true), get_model_water_level(0.66, false), get_model_water_level(0.9, true)), (0.7, 0.66, 0.9));
}

/// ModelState.Equal: `waterLevel` and `ducking` within 0.001, `inheritedVelocity` not compared.
#[test]
fn model_states_within_the_tolerance_are_equal() {
    let a = ModelState { flags: 4, water_level: 0.5, ..Default::default() };
    let v = rsf_proto::generated::unityengine::Vector3 { x: 1.0, y: 0.0, z: 0.0 };
    assert!(equal(&a, &ModelState { water_level: 0.5005, ducking: 0.0005, inherited_velocity: v.clone(), ..a.clone() }));
    assert!(!equal(&a, &ModelState { water_level: 0.502, ..a.clone() }));
    assert!(!equal(&a, &ModelState { flags: 5, ..a.clone() }));
    assert!(!equal(&a, &ModelState { look_dir: v, ..a.clone() }));
}

#[test]
fn body_offsets() {
    assert_eq!(get_offset(true).y, 0.55);
    assert_eq!(get_offset(false).y, 0.9);
}

#[test]
fn player_names_are_printable_trimmed_and_never_blank() {
    assert_eq!(sanitize_player_name_string("  bob\u{7}  ", 76561198000000000), "bob");
    assert_eq!(sanitize_player_name_string(" \t ", 42), "42");
    assert_eq!(sanitize_player_name_string(&"x".repeat(40), 1).len(), 32);
}

#[test]
fn reserve_bot_ids_frees_the_gaps() {
    let mut world = World::new();
    reserve_bot_ids(&mut world, &mut [5, 2, 3]);
    let ids = world.resource::<BotIds>();
    assert_eq!(ids.free_bot_ids, vec![1, 4]);
    assert_eq!(ids.bot_id_counter, 6);
}

fn birthday_world() -> World {
    let mut world = World::new();
    world.insert_resource(SimTime::default());
    world.insert_resource(rsf_server::persist::Persist::default());
    world
}

#[test]
fn birthday_is_7_to_16_december_cached_a_minute() {
    let mut world = birthday_world();
    assert!(is_birthday(&mut world, Some((12, 7))));
    // cached: a later date within the minute keeps the answer
    assert!(is_birthday(&mut world, Some((1, 1))));
    world.resource_mut::<SimTime>().now = Duration::from_secs(61);
    assert!(!is_birthday(&mut world, Some((12, 17))));
}

#[test]
fn birthday_runs_7_to_16_december_on_vanillas_date() {
    // 2026-12-<d> 00:00:00 UTC, or its 23:59:59
    let at = |d: u32, end: bool| 1_796_083_200 + (d - 1) * 86_400 + if end { 86_399 } else { 0 };
    assert_eq!(month_day(at(1, false)), (12, 1));
    assert_eq!(month_day(1_793_404_800), (10, 31));
    for (t, want) in [(at(6, true), false), (at(7, false), true), (at(16, true), true), (at(17, false), false), (1_793_404_800, false)] {
        assert_eq!(is_birthday(&mut birthday_world(), Some(month_day(t))), want, "{t} = {:?}", month_day(t));
    }
    assert!(!is_birthday(&mut birthday_world(), None), "an unrecorded date is no birthday");
}

//! Decompile cases of the breadth-pass BasePlayer / PlayerInventory helpers (`entity::player_*`).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::entity::player_cleanup::{BotIds, reserve_bot_ids};
use rsf_server::entity::player_flags::{has_flags, pf};
use rsf_server::entity::player_inv_find::is_birthday;
use rsf_server::entity::player_misc::sanitize_player_name_string;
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

#[test]
fn birthday_is_7_to_16_december_cached_a_minute() {
    let mut world = World::new();
    world.insert_resource(SimTime::default());
    assert!(is_birthday(&mut world, (12, 7)));
    // cached: a later date within the minute keeps the answer
    assert!(is_birthday(&mut world, (1, 1)));
    world.resource_mut::<SimTime>().now = Duration::from_secs(61);
    assert!(!is_birthday(&mut world, (12, 17)));
}

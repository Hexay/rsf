//! Unit tests of the round-5 small-deployable breadth ports (`deployable::small`).

use rsf_physics::v3;
use rsf_server::deployable::small::{
    beehive_port as bee, buried_items_port as bi, displaying_box_port as dbx, entity_flag_port as ef, junk_port as jp,
    legacy_shelter_port as ls, metal_detector_port as md, vine_port as vp,
};

fn group(objects_removed: i32, pop: i32) -> jp::SpawnGroupView {
    jp::SpawnGroupView {
        reset_behavior: jp::ResetBehavior::Default,
        contains_npcs: false,
        objects_removed,
        current_population: pop,
        instances_looted: false,
    }
}

#[test]
fn junk_pile_empty_rules_differ_for_dive_sites() {
    assert!(jp::spawn_groups_empty(jp::JunkKind::JunkPile, &[group(1, 3)], None));
    assert!(!jp::spawn_groups_empty(jp::JunkKind::JunkPile, &[group(0, 3)], None));
    assert!(!jp::spawn_groups_empty(jp::JunkKind::DiveSite, &[group(0, 3)], None));
    assert!(jp::spawn_groups_empty(jp::JunkKind::DiveSite, &[group(0, 0)], None));
    assert!(!jp::spawn_groups_empty(jp::JunkKind::DiveSite, &[group(0, 0)], Some(1)));
}

#[test]
fn junk_pile_sinks_after_three_empty_checks() {
    let mut s = jp::JunkPileState::new(jp::JunkKind::JunkPile);
    let g = [group(1, 0)];
    assert!(jp::check_empty(&mut s, &g, None, |_| false).is_empty());
    assert!(jp::check_empty(&mut s, &g, None, |_| false).is_empty());
    let out = jp::check_empty(&mut s, &g, None, |_| false);
    assert_eq!(out.last(), Some(&jp::JunkEffect::SinkAndDestroy));
    assert!(jp::check_empty(&mut s, &g, None, |_| true).is_empty());
    assert_eq!(s.time_wanting_despawn, 0.0);
}

#[test]
fn junk_coroutine_waits_then_spawns_each_group() {
    let mut c = jp::spawn_initial_coroutine(2);
    let mut spawned = Vec::new();
    assert!(c.move_next(|i| spawned.push(i)));
    assert_eq!(c.current(), jp::CoroutineYield::WaitForSeconds(1.0));
    assert!(c.move_next(|i| spawned.push(i)));
    assert!(c.move_next(|i| spawned.push(i)));
    assert!(!c.move_next(|i| spawned.push(i)));
    assert_eq!(spawned, [0, 1]);
}

fn item(uid: u64) -> bi::BuryItem {
    bi::BuryItem { uid, item_id: Some(7), allow_burying: true, condition: None, first_ownership: None, skin: 0 }
}

#[test]
fn buried_items_bump_duplicate_expiry_and_prune() {
    let mut s = bi::BuriedItemsState::default();
    s.register(&item(1), 0.0, 0.0, || 0.0, 1000);
    s.register(&item(2), 0.0, 0.0, || 0.0, 1000);
    s.register(&item(3), 0.0, 0.0, || 0.9, 1000);
    let keys: Vec<i64> = s.item_expiry_tracking.keys().copied().collect();
    assert_eq!(keys, [86_401_000, 86_401_001]);
    assert_eq!(s.add_items(10.0, 10.0).len(), 2);
    s.do_update(86_401_000);
    assert_eq!(s.item_expiry_tracking.len(), 1);
    let Some(saved) = s.save(true, 86_401_000) else { panic!("disk save") };
    assert_eq!(saved.buried_items[0].expiry_time_diff, 1);
    assert_eq!(saved.buried_items[0].condition, -1.0);
}

#[test]
fn beehive_grades_and_temperature() {
    assert_eq!(bee::xp_to_grade(599.0), bee::NucleusGrade::Grade2);
    assert_eq!(bee::xp_to_grade(600.0), bee::NucleusGrade::Grade1);
    let f = |_: rsf_physics::Vec3, _: &[rsf_physics::Vec3]| true;
    let mut s = bee::BeeSenses {
        climate_temperature: 5.0,
        artificial_temperature: 12.0,
        fires_around: 0,
        is_outside: true,
        rain: 0.3,
        inside_mod_is_outside: &f,
        position: v3(0.0, 0.0, 0.0),
    };
    assert_eq!(bee::calculate_temperature(&s), 16.0);
    s.climate_temperature = 12.0;
    assert_eq!(bee::calculate_temperature(&s), 20.0);
    s.fires_around = 1;
    assert_eq!(bee::calculate_rain(&s), 0.0);
}

#[test]
fn beehive_honeycomb_accumulates() {
    let mut s = bee::BeehiveState { has_nucleus: true, growth_rate: 0.25, ..Default::default() };
    let mut fx = Vec::new();
    assert_eq!(bee::generate_honey_comb(&mut s, 0, Some(10), &mut fx), bee::HoneyComb::NotYet);
    assert_eq!(bee::generate_honey_comb(&mut s, 0, Some(10), &mut fx), bee::HoneyComb::Create { nucleus_xp: Some(12) });
    assert_eq!(s.create_new_comb_accumulator, 0.0);
}

#[test]
fn shelter_list_never_dedups_and_decay_waits_for_door() {
    let mut list = ls::SheltersPerPlayer::default();
    ls::add_to_shelter_list(&mut list, 5, 100);
    ls::add_to_shelter_list(&mut list, 5, 100);
    assert_eq!(ls::get_shelter_count(&list, 5), 2);
    assert_eq!(ls::get_shelter_count(&list, 0), 0);
    let Some(r) = ls::can_build_shelter(&list, 5, true) else { panic!("a shelter") };
    assert!(!r.result);
    let mut s = ls::LegacyShelterState::default();
    assert_eq!(ls::get_entity_decay_duration(&mut s, || Some(10.0)), f32::MAX);
    s.last_interacted_with_door = 64800.0;
    assert_eq!(ls::get_entity_decay_duration(&mut s, || Some(10.0)), 10.0);
}

#[test]
fn vine_flat_parabola_peaks_mid_swing() {
    let p = vp::sample_parabola(v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), -4.0, 0.5, true);
    assert_eq!((p.x, p.y), (5.0, -4.0));
    let mut t = vp::VineTreeState::default();
    vp::set_spawned_vine(&mut t, 2, Some(9));
    assert_eq!(t.spawned_vines, [0, 0, 9]);
    assert_eq!(vp::get_spawned_vine(&mut t, 0), None);
}

#[test]
fn metal_source_nearest_and_sweet_spot() {
    let mut s = md::MetalSource {
        position: v3(0.0, 0.0, 0.0),
        min_sources: 2,
        max_sources: 5,
        spawn_radius_min: 4.0,
        spawn_radius_max: 6.0,
        spawn_radius_buffer: 1.0,
        spawn_radius: 5.0,
        spawn_locations: vec![v3(1.0, 0.0, 0.0), v3(3.0, 0.0, 0.0)],
    };
    assert_eq!(md::find_nearest_sub_source(&s, v3(2.9, 0.0, 0.0)), v3(3.0, 0.0, 0.0));
    assert_eq!(md::verify_sweet_spot_position(&s, v3(0.0, 0.0, 0.0), v3(1.2, 0.0, 0.0)), (true, v3(1.0, 0.0, 0.0)));
    let fx = md::remove_sweet_spot_and_create_flag(&mut s, v3(3.0, 0.0, 0.0), 0.2);
    assert_eq!(fx.last(), Some(&md::SourceEffect::SendNetworkUpdateImmediate));
    assert_eq!(s.spawn_locations.len(), 1);
}

#[test]
fn displaying_box_proportions_cache() {
    let mut b = dbx::DisplayingBox { capacity: 4, dirty_cache: true, ..Default::default() };
    dbx::pre_init_shared(&mut b, &[(99, 1)], &[(dbx::CATEGORY_MISC, 0.5)]);
    let items = [(99, 3), (1, dbx::item_category::FOOD), (2, 3)];
    let mut p = Vec::new();
    assert!(!dbx::get_resource_proportions(&mut b, &items, &mut p));
    assert_eq!((p[1], p[15], p[16]), (0.25, 0.25, 0.125));
    p.clear();
    assert!(dbx::get_resource_proportions(&mut b, &items, &mut p));
}

#[test]
fn flag_toggle_fires_first_then_on_change() {
    let mut t = ef::FlagToggle {
        run_clientside: true,
        run_serverside: true,
        flag: 2,
        flag_check: ef::FlagCheck::All,
        not_flag: 0x40,
        has_run_once: false,
        last_toggle_on: false,
    };
    assert_eq!(ef::toggle_do_update(&mut t, 0), Some(false));
    assert_eq!(ef::toggle_do_update(&mut t, 0), None);
    assert_eq!(ef::toggle_do_update(&mut t, 2), Some(true));
    assert_eq!(ef::toggle_do_update(&mut t, 0x42), Some(false));
    let tod = ef::FlagTod { desired_flag: 2, on_at_night: true };
    assert_eq!(ef::tod_do_time_check(&tod, 0, Some(true)), Some(2));
    assert_eq!(ef::tod_do_time_check(&tod, 0, None), None);
}

#[test]
fn shredder_sway_is_zero_at_lerp_start() {
    use rsf_physics::{Quat, Vec3};
    use rsf_server::deployable::small::shredder_pose_port as sp;
    let f = sp::ShreddedFrame {
        shred_dir: v3(0.0, 0.0, 1.0),
        shred_dir_neg: v3(0.0, 0.0, -1.0),
        forward: v3(0.0, 0.0, 1.0),
        liftable_up: Vec3::UP,
        shredder_right: v3(1.0, 0.0, 0.0),
        entry_rotation: Quat::IDENTITY,
    };
    assert_eq!(sp::shredded_rotation(&f, 12.5, 0.0, 3.0, 1.0), Quat::IDENTITY);
}

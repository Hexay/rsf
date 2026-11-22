use rsf_server::clocks::persistent_timer_port::{PersistentTimer, PersistentTimerSet, SavedTimer, TimerEffect};
use rsf_server::combat::combat_log_port::{CombatLog, CombatLogs, Event, GetArgs, format_area, get};
use rsf_server::gather::resource_port::find_best_stage;
use rsf_server::io::powergrid_port::{find_sorted_insert_index, restore_fuse_insertion_order};
use rsf_server::math::Vec3;
use rsf_server::users::player_state_port::MruDictionary;
use rsf_server::world::map_helper_port::{grid_to_position, grid_to_string, position_to_string, string_to_grid};

#[test]
fn map_grid_names_cells_like_vanilla() {
    assert_eq!(position_to_string(4000, Vec3::new(0.0, 0.0, 0.0)), "N13");
    assert_eq!(grid_to_string((26, 3)), "AA3");
    assert_eq!(grid_to_string((-4, 0)), "A0");
    assert_eq!(string_to_grid("aa3"), Some((26, 3)));
    assert_eq!(string_to_grid("3a"), None);
    assert_eq!(grid_to_position(4000, (0, 0)), Vec3::new(-1926.0, 0.0, 1926.0));
}

#[test]
fn hit_area_formats_flags() {
    assert_eq!(format_area(0), "None");
    assert_eq!(format_area(-1), "Generic");
    assert_eq!(format_area(1), "Head");
    assert_eq!(format_area(3), "Head, Chest");
}

#[test]
fn combat_log_trims_and_formats() {
    let mut logs = CombatLogs::default();
    let mut log = CombatLog { user_id: 7, ..Default::default() };
    log.init(&mut logs);
    for t in 0..3 {
        log.log_event(&mut logs, Event { time: t as f32, attacker: "you".into(), ..Default::default() }, t as f32, 2);
    }
    assert_eq!(logs.0[&7].len(), 2);
    assert_eq!(log.last_active, 2.0);
    let args = GetArgs { count: 10, now: 11.5, combatlogdelay: 10, ..Default::default() };
    let out = get(logs.0.get(&7), &args);
    assert!(out.ends_with("+ 1 event in the last 10 seconds"), "{out}");
    assert_eq!(get(None, &args), "");
}

#[test]
fn persistent_timers_save_and_reload() {
    let mut set = PersistentTimerSet::default();
    let mut fx = Vec::new();
    set.register(PersistentTimer::new(5), &mut fx);
    set.register(PersistentTimer::new(5), &mut fx);
    assert_eq!(fx, vec![TimerEffect::DuplicateId { id: 5 }]);
    set.timers[0].start(10.0, 30.0, &mut fx);
    let mut saved = Vec::new();
    set.save(&mut saved, 20.0);
    assert_eq!(saved, vec![SavedTimer { id: 5, remaining: 20.0 }]);
    let mut fx = Vec::new();
    set.load(Some(&[SavedTimer { id: 5, remaining: 0.0 }]), 0.0, &mut fx);
    assert_eq!(fx, vec![TimerEffect::OnElapsed { id: 5 }]);
}

#[test]
fn powergrid_sorted_insert_and_fuse_order() {
    assert_eq!(find_sorted_insert_index(&[1.0, 2.0, 2.0, 5.0], 2.0), 3);
    assert_eq!(find_sorted_insert_index(&[], 2.0), 0);
    let mut inserted = vec![1, 2, 3, 4];
    let mut order = Some(vec![3, 9, 1]);
    restore_fuse_insertion_order(&mut inserted, &mut order);
    assert_eq!(inserted, vec![3, 1, 2, 4]);
    assert_eq!(order, None);
}

#[test]
fn staged_resource_best_stage() {
    let stages = [0.75, 0.5, 0.0];
    assert_eq!(find_best_stage(&stages, 100.0, 100.0), 0);
    assert_eq!(find_best_stage(&stages, 60.0, 100.0), 1);
    assert_eq!(find_best_stage(&stages, 0.0, 100.0), 2);
    assert_eq!(find_best_stage(&[], 0.0, 100.0), -1);
}

#[test]
fn mru_evicts_least_recent() {
    let mut m = MruDictionary::new(2);
    let mut ev = Vec::new();
    assert!(m.add(1, "a", &mut ev).is_ok());
    assert!(m.add(2, "b", &mut ev).is_ok());
    assert!(m.try_get_value(&1).is_some());
    assert!(m.add(3, "c", &mut ev).is_ok());
    assert_eq!(ev, vec![(2, "b")]);
    assert_eq!(m.eviction_count, 1);
    assert!(m.add(3, "d", &mut ev).is_err());
}

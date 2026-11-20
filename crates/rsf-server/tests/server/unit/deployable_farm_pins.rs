use rsf_server::deployable::farm::pins::*;

#[test]
fn the_origin_is_the_earliest_tick_and_the_check_its_first_tick_frame() {
    let rate = 5.0 / 3600.0;
    let row = |t: f64, ticks: f64| [t, 100.0, 99.0 - ticks * rate, 0.0, 0.0, 0.0];
    let snaps = [row(0.3, 0.0), row(3.5, 3.0), row(6.01, 6.0), row(17.01, 17.0), row(20.4, 20.0)];
    let (origin, health) = grid(&snaps, 2, rate).unwrap();
    assert!((origin - 0.01).abs() < 1e-6, "{origin}");
    assert!(health.is_some_and(|h| (h - 6.01).abs() < 1e-6), "{health:?}");
}

#[test]
fn an_unconfirmed_or_late_origin_is_ambiguous() {
    let rate = 5.0 / 3600.0;
    // ticks at 0.2 + k; every later snapshot ~140 ms behind its tick, the first 76 ms
    let row = |t: f64, tick: f64| [t, 100.0, 99.0 - (tick - 0.2) * rate, 0.0, 0.0, 0.0];
    let late = [row(0.276, 0.2), row(9.34, 9.2), row(52.345, 52.2), row(85.36, 85.2)];
    assert_eq!(grid(&late, 2, rate), None, "the origin may not follow the first snapshot");
    let single = [row(54.8, 54.2), row(56.9, 56.2)];
    assert_eq!(grid(&single, 2, rate), None, "one estimate confirms nothing");
}

#[test]
fn a_rise_ends_the_fit_and_no_decay_gives_none() {
    let rate = 1.0;
    let snaps = [[0.0, 0.0, 50.0, 0.0, 0.0, 0.0], [1.0, 0.0, 60.0, 0.0, 0.0, 0.0], [2.0, 0.0, 40.0, 0.0, 0.0, 0.0]];
    assert_eq!(grid(&snaps, 2, rate), None);
}

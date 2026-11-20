use rsf_server::metabolism::tod::*;

const NOON: i64 = 0x4000_0000_0000_0000 | (738_000 * TICKS_PER_DAY + 12 * 36_000_000_000);

#[test]
fn the_cycle_keeps_whole_milliseconds() {
    let c = Cycle::from_ticks(NOON & TICKS_MASK);
    assert_eq!(c.ticks(), NOON & TICKS_MASK);
    assert_eq!(TodClock::load(NOON, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 80.0).binary(), NOON);
    let odd = (NOON & TICKS_MASK) + 1234 * TICKS_PER_MS;
    let back = Cycle::from_ticks(odd).ticks();
    assert!(back % TICKS_PER_MS == 0 && (back - odd).abs() <= 4 * TICKS_PER_MS, "f32 Hour keeps ~3.4 ms at noon");
}

#[test]
fn the_cycle_date_is_gregorian() {
    assert_eq!(Cycle { day: 0, hour: 0.0 }.date(), (1, 1, 1));
    assert_eq!(Cycle { day: 719_162, hour: 0.0 }.date(), (1970, 1, 1));
    assert_eq!(Cycle { day: 738_944, hour: 0.0 }.date(), (2024, 2, 29));
}

#[test]
fn a_frame_runs_whole_steps_and_keeps_the_rest() {
    let mut c = TodClock::load(NOON, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 80.0);
    c.frame(0.05, 80.0);
    let moved = ((c.binary() - NOON) as f64 / 1e7) as f32;
    assert!((moved - 0.6).abs() < 0.002, "one 1/30 s step at 18× is 0.6 game s: {moved}");
    assert!((c.fraction - (0.05 - STEP)).abs() < 1e-6);
}

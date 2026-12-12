use super::*;

fn at_x(x: f32) -> Transform {
    Transform::from_xyz(x, 0.0, 0.0)
}

/// Snapshots x = 0, 1, 2 arriving every 0.1 s (server time 100.0.., client time 10.0..).
fn moving() -> (PositionLerp, LerpClock) {
    let (mut l, mut clock) = (PositionLerp::new(LerpParams::default()), LerpClock::default());
    for i in 0..3 {
        let dt = i as f32 * 0.1;
        l.snapshot(&mut clock, &at_x(i as f32), 100.0 + dt, 10.0 + dt);
    }
    (l, clock)
}

/// The x shown at `now` (NaN without a snapshot).
fn tick_x(l: &PositionLerp, now: f32, extrapolation: f32) -> f32 {
    l.query(now, DELAY, extrapolation, SMOOTHING)
        .map_or(f32::NAN, |s| s.tick.pos.x)
}

fn near(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() < eps
}

#[test]
fn reads_delay_plus_half_smoothing_behind() {
    let (l, clock) = moving();
    assert!(near(clock.offset, -90.0, 1e-3));
    assert!(near(tick_x(&l, 10.25, 1.0), 1.0, 1e-3));
}

#[test]
fn extrapolates_up_to_the_limit_then_holds() {
    let (l, _) = moving();
    assert!(near(tick_x(&l, 10.9, 1.0), 7.5, 1e-2));
    assert!(near(tick_x(&l, 12.0, 1.0), 2.0, 1e-3));
}

#[test]
fn no_extrapolation_holds_the_last_snapshot() {
    let (l, _) = moving();
    assert!(near(tick_x(&l, 10.9, 0.0), 2.0, 1e-3));
}

#[test]
fn late_snapshots_keep_the_lowest_offset() {
    let (mut l, mut clock) = moving();
    l.snapshot(&mut clock, &at_x(3.0), 100.3, 10.5);
    assert!(near(clock.offset, -90.0, 1e-3));
    assert!(near(l.last.map_or(f32::NAN, |s| s.time), 10.3, 1e-3));
}

#[test]
fn idles_out_after_ten_seconds_without_a_snapshot() {
    let (mut l, _) = moving();
    l.cycle(&at_x(2.0), 15.0, 0.016);
    assert!(l.enabled);
    l.cycle(&at_x(2.0), 20.3, 0.016);
    assert!(!l.enabled);
}

#[test]
fn snap_to_forgets_history() {
    let (mut l, mut clock) = moving();
    l.snap_to(&mut clock, &at_x(-5.0), 100.2, 10.2);
    assert!(near(tick_x(&l, 10.25, 1.0), -5.0, 1e-3));
}

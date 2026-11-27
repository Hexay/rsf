use rsf_server::item_physics::net_position::*;

#[test]
fn six_ticks_follow_the_last_change() {
    let mut t = PositionTick { next: 0.0, stopped: 0, changed: true, rate: RATE, fixed_time: true, group: true };
    assert!(tick(&mut t));
    let sent = (0..10).filter(|_| tick(&mut t)).count();
    assert_eq!(sent, 6);
    t.changed = true;
    assert!(tick(&mut t));
    assert_eq!(t.stopped, 0);
}

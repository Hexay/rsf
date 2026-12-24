use rsf_server::item_physics::physx::wheel_stand_ins::Rest;

#[test]
fn a_parked_bike_sleeps_past_ten_seconds() {
    let mut r = Rest { last_moving: 0.0625, asleep: false };
    assert!(!r.step(10.0625, false, true));
    assert!(r.step(10.125, false, true) && r.asleep);
    assert!(!r.step(10.1875, true, false) && !r.asleep, "a driver wakes it");
    assert!(!r.step(20.1875, false, true));
}

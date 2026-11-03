//! `rsf.pins` `ballista_ticks`: a pinned rider's gun turns only on vanilla's ticks — before the
//! input vanilla ran them before, with vanilla's dt — not on its own 15 ms schedule.

use std::collections::{HashMap, VecDeque};

use super::ballista_fixture::*;
use crate::entity::Transform;
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::math::unity::{self as u, FORWARD};
use crate::vehicle::ballista::tick_pins::TickPin;

fn pin(b: &mut Bal, ticks: &[(u32, f32)]) {
    let q: VecDeque<TickPin> = ticks.iter().map(|&(after, dt)| TickPin { t: 0.0, after, dt: dt.to_bits() }).collect();
    let mut pins = SpawnPins::default();
    pins.vehicles.ballista_ticks = HashMap::from([("7".to_string(), q)]);
    b.h.sim.world_mut().insert_resource(pins);
}

fn yaw(b: &Bal) -> f32 {
    b.h.sim.world().get::<Transform>(b.gun).unwrap().rotation.y
}

#[test]
fn pinned_ticks_run_before_their_input_with_vanillas_dt() {
    let mut b = Bal::new();
    b.mount();
    assert!(b.mounted());
    pin(&mut b, &[(1, 1.0)]);
    b.set_aim(u::rotate(u::euler(rsf_physics::v3(0.0, 90.0, 0.0)), FORWARD));
    b.run(20);
    assert!(yaw(&b).abs() < 1e-3, "own schedule turned a pinned gun: {}", yaw(&b));
    b.tick(Vec3::default(), 0);
    assert!(yaw(&b).abs() < 1e-3, "the tick after input 1 ran at input 1");
    b.tick(Vec3::default(), 0);
    assert!((yaw(&b) - 90.0).abs() < 1e-2, "{}", yaw(&b));
}

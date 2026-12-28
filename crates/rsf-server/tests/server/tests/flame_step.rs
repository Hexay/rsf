//! `FlameThrower.FlameTick` on vanilla's recorded wall-clock step (`clocks::reads::FLAME_TICK`).

use serde_json::json;

use super::base_harness::*;
use crate::clocks::reads::FLAME_TICK;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::gather::pins::SpawnPins;
use crate::item::moves::BELT;
use crate::truth::Prefabs;
use crate::weapons::flamethrower::{ammo, server_init, set_flame_state};

/// Fuel left of 100 after one tick at 10 a second (lighting it costs one).
fn left(step: Option<f32>) -> Option<i32> {
    let (mut b, _) = base(0.0, 0.0, 85);
    let (_, held) = b.give("building.planner", 1, BELT);
    let w = b.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(held)];
    let prefab = w.get::<Networkable>(e).unwrap().prefab_id;
    let flame = crate::truth::flamethrower::parse(&json!({"fuelPerSec": 10.0, "maxAmmo": 100}), &["FlameThrower".into()]);
    w.resource_mut::<Prefabs>().get_mut(prefab).unwrap().fields.flamethrower = flame;
    server_init(w, e, Some(100));
    if let Some(step) = step {
        let tt = (crate::determinism::start::time(w) + 0.15).to_bits();
        let mut pins = SpawnPins::default();
        pins.clocks.real_read = serde_json::from_value(json!({"0": [{"t": 0.0, "tt": tt, "state": FLAME_TICK, "rts": [step.to_bits()]}]})).unwrap();
        w.insert_resource(pins);
    }
    set_flame_state(w, e, true);
    advance(&mut b, 200);
    ammo(b.h.sim.world(), e)
}

#[test]
fn a_flame_tick_burns_for_the_recorded_step() {
    assert_eq!(left(None), Some(98), "0.15 s, the clock's own");
    assert_eq!(left(Some(0.45)), Some(95));
}

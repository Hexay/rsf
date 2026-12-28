//! HBHFSensor.SetConfig through its RPC: who it counts (Reserved3 authorized, Reserved4 others) and the clamped range.

use std::time::Duration;

use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::base::flags::{RESERVED3, RESERVED4};
use crate::deployable::ctx;

const SENSOR: u32 = 0x7200_0021;

fn args(authed: bool, others: bool, range: i32) -> Vec<u8> {
    let mut a = vec![u8::from(authed), u8::from(others)];
    a.extend(range.to_le_bytes());
    a
}

#[test]
fn set_config_sets_the_filters_and_the_clamped_range() {
    let extra = Extra {
        prefabs: vec![json!({"prefabID": SENSOR, "path": "assets/test/hbhf.prefab", "type": "HBHFSensor",
            "typeChain": ["HBHFSensor", "BaseDetector", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
            "fields": {"ioType": "Electric", "inputs": [], "outputs": []}})],
        ..Default::default()
    };
    let mut l = Lab::joined(Harness::with_content(|_| {}, content(&extra)));
    let e = l.spawn(SENSOR, 1.5);
    let (w, me) = (l.c.h.sim.world(), l.player);
    assert!(crate::entity::guards::is_visible(w, e, me, 3.0), "the player sees the sensor");
    assert!(crate::privilege::lookup::can_build(w, me));
    let mut set = |a: Vec<u8>| {
        l.call(e, "HBHFSensor.SetConfig", a);
        l.c.h.advance(Duration::from_millis(300));
        let w = l.c.h.sim.world_mut();
        let id = crate::io::node_id(w, e).unwrap();
        let range = crate::io::with_io(w, |io| match &io.n(id).kind {
            rsf_io::kind::Kind::Hbhf(h) => h.range,
            k => panic!("{k:?}"),
        });
        (ctx::has(w, e, RESERVED3), ctx::has(w, e, RESERVED4), range)
    };
    assert_eq!(set(args(true, false, 6)), (true, false, 6));
    assert_eq!(set(args(false, true, 99)), (false, true, 10));
    assert_eq!(set(args(true, true, 0)), (true, true, 2));
}

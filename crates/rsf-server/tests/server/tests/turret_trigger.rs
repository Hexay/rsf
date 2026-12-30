//! A replayed player turret's trigger holds who vanilla recorded, not who stands in ours' (`autoturret::replay::recorded_contents`).

use std::time::Duration;

use rsf_io::kind::Kind;
use serde_json::json;

use super::turret_rc::setup;
use crate::clocks::sentry::trigger::{ENTER, HELD};
use crate::entity::Networkable;
use crate::gather::pins::SpawnPins;
use crate::io::{IoState, node_id};

#[test]
fn a_player_turret_wakes_when_vanillas_player_entered() {
    let (mut h, player, turret, _) = setup();
    let w = h.sim.world_mut();
    let id = |e| w.get::<Networkable>(e).unwrap().id.0;
    let (key, who) = (id(turret).to_string(), id(player));
    let now = crate::determinism::start::time(w);
    let read = |at: f32, state: &str, rts: &[u64]| json!({"t": 0.0, "tt": (now + at).to_bits(), "state": state, "rts": rts});
    let mut pins = SpawnPins::default();
    pins.clocks.real_read = serde_json::from_value(json!({key.as_str(): [read(0.0, HELD, &[0, 0, 0, 0]), read(0.25, ENTER, &[who])]})).unwrap();
    w.insert_resource(pins);
    let dirty = |h: &super::harness::Harness| {
        let w = h.sim.world();
        match &w.resource::<IoState>().io.nodes[&node_id(w, turret).unwrap()].kind {
            Kind::AutoTurret(t) => t.auth_dirty,
            k => panic!("{k:?}"),
        }
    };
    h.advance(Duration::from_millis(150));
    assert!(!dirty(&h), "the mark found it clean, though the player stands beside it");
    h.advance(Duration::from_millis(200));
    assert!(dirty(&h), "the entry sets authDirty; an offline turret scans nothing");
}

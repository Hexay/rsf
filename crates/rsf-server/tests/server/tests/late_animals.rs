//! A replay's recorded animal that vanilla spawned inside the window: at its recorded birth, then along its recorded states
//! and the switches nobody received, until its track begins.

use rsf_net::Packet;
use serde_json::json;

use super::animals::{BEAR, content};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use crate::animal::{puppet, shadow};
use crate::clocks::tick::{Tick, TickData};
use crate::entity::saved::LimitNetworking;
use crate::entity::{NetIds, Networkable, Transform};
use crate::gather::pins::{SpawnPins, WorldPin};
use crate::math::Vec3;

/// A bear seen beside player 1 from 2 s on, its recorded states at `(seconds from now, metres from there)`, spawned at the
/// first, and switched unseen to player 1's group at `switch`: in which of the half seconds player 1 got it.
fn sent(states: &[(f32, f32)], switch: Option<f64>) -> Vec<bool> {
    let mut f = Fight::with(content());
    let me = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let uid = w.resource::<NetIds>().last() + 1;
    let group = w.get::<Networkable>(me).unwrap().group;
    let at = w.get::<Transform>(me).unwrap().position;
    let step = json!({"t": 2.0, "pos": [at.x + 2.0, at.y, at.z], "rot": [0.0, 0.0, 0.0], "group": group});
    let unseen: Vec<_> = switch.map(|t| json!({"t": t, "group": group})).into_iter().collect();
    let mut pins = SpawnPins::default();
    pins.animals = serde_json::from_value(json!({"pins": [{"uid": uid, "track": [step], "unseen": unseen}]})).unwrap();
    let now = w.resource::<crate::sim::SimTime>().seconds();
    let entry = |&(dt, d): &(f32, f32)| {
        let pos = [at.x + d, at.y, at.z].map(f32::to_bits);
        Tick::from(TickData { tt: Some((now + dt).to_bits()), state: Some("Roam".into()), pos: Some(pos), rot: Some([0; 3]), ..Default::default() })
    };
    pins.clocks.gen2_state.insert(uid.to_string(), states.iter().map(entry).collect());
    w.insert_resource(pins);
    puppet::init(w);
    puppet::start_clock(w);
    let pin: WorldPin = serde_json::from_value(json!({"uid": uid, "prefab": BEAR, "pos": [at.x + 2.0, at.y, at.z], "rot": [0.0, 0.0, 0.0], "at": 0.0})).unwrap();
    let (pos, rot) = shadow::spawn_pose(w, &pin);
    let e = crate::entity::spawn::spawn_prefab(w, BEAR, pos, rot, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    assert_eq!(w.get::<Networkable>(e).unwrap().id.0, uid);
    (0..5)
        .map(|_| {
            let out = f.wait(0.5);
            assert!(f.h.sim.world().get::<LimitNetworking>(e).is_none());
            packets(&out, 1).iter().any(|p| matches!(p, Packet::Entities(s) if s.entity.base_networkable.as_ref().is_some_and(|n| n.uid.0 == uid)))
        })
        .collect()
}

/// accept-silent-v1's bear 26397: born 100 m from where it is seen 76 s later.
#[test]
fn born_elsewhere_it_is_sent_when_its_track_begins() {
    assert_eq!(sent(&[(0.01, 400.0)], None), [false, false, false, true, false]);
}

/// Its recorded states bring it to the players before its track does: ours' groups say so, not the track.
#[test]
fn a_recorded_state_brings_it_into_sight() {
    assert_eq!(sent(&[(0.01, 400.0), (0.7, 2.0)], None)[..3], [false, true, false]);
}

/// train-drive-v1's boar 28920: it walked into the group between two states, 0.37 s before its first sighting.
#[test]
fn an_unseen_switch_brings_it_into_sight() {
    assert_eq!(sent(&[(0.01, 400.0)], Some(0.7))[..3], [false, true, false]);
}

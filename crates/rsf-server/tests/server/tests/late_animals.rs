//! A replay's recorded animal that vanilla spawned inside the window, placed where a viewer first saw it.

use rsf_net::Packet;
use serde_json::json;

use super::animals::{BEAR, animal, content};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use crate::animal::puppet;
use crate::clocks::tick::{Tick, TickData};
use crate::entity::saved::LimitNetworking;
use crate::entity::{NetIds, Networkable, Transform};
use crate::gather::pins::SpawnPins;

/// A bear seen beside the players from 1 s on, its recorded birth `away` metres from there: whether it is limited
/// then, and whether player 1 got it in the first half second and in the second after.
fn spawned(away: Option<f32>) -> (bool, [bool; 2]) {
    let mut f = Fight::with(content());
    let me = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let uid = w.resource::<NetIds>().last() + 1;
    let group = w.get::<Networkable>(me).unwrap().group;
    let at = w.get::<Transform>(me).unwrap().position;
    let step = json!({"t": 1.0, "pos": [at.x + 2.0, at.y, at.z], "rot": [0.0, 0.0, 0.0], "group": group});
    let mut pins = SpawnPins::default();
    pins.animals = serde_json::from_value(json!({"pins": [{"uid": uid, "track": [step]}]})).unwrap();
    if let Some(d) = away {
        let tt = (w.resource::<crate::sim::SimTime>().seconds() + 0.01).to_bits();
        let pos = [at.x + d, at.y, at.z].map(f32::to_bits);
        let born = Tick::from(TickData { tt: Some(tt), state: Some("Roam".into()), pos: Some(pos), rot: Some([0; 3]), ..Default::default() });
        pins.clocks.gen2_state.insert(uid.to_string(), [born].into());
    }
    w.insert_resource(pins);
    puppet::init(w);
    puppet::start_clock(w);
    let (e, id) = animal(&mut f, BEAR);
    assert_eq!(id, uid);
    let limited = f.h.sim.world().get::<LimitNetworking>(e).is_some();
    let got = [0.5, 1.0].map(|dt| {
        packets(&f.wait(dt), 1).iter().any(|p| matches!(p, Packet::Entities(s) if s.entity.base_networkable.as_ref().is_some_and(|n| n.uid.0 == uid)))
    });
    (limited, got)
}

/// accept-silent-v1's bear 26397: born 100 m off at 46 s, seen at 122 s; till then its hits went to who stood near that place.
#[test]
fn born_elsewhere_it_is_out_of_sight_until_it_was_seen() {
    assert_eq!(spawned(Some(400.0)), (true, [false, true]));
}

/// relations-corpse-r36: born where it was seen, or its birth unrecorded, it is there from its spawn on.
#[test]
fn born_there_it_is_in_sight_at_once() {
    for away in [Some(2.0), None] {
        let (limited, got) = spawned(away);
        assert!(!limited && got[0], "{away:?}");
    }
}

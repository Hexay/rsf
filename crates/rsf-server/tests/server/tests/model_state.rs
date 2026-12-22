//! `OnModelState`: a player's changed model state reaches its whole group at its own update, once per change.

use std::time::Duration;

use rsf_net::{Packet, TickStream};
use rsf_proto::Message;
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};

use super::harness::*;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::Player;
use crate::entity::player_shape::PlayerShape;
use crate::entity::save::{SaveInfo, save};
use crate::math::Vec3;
use crate::net::ConnId;

const DUCKED: i32 = 1;
const ON_GROUND: i32 = 4;
/// Two player updates (8 Hz) and a collider refresh (0.25 ± 0.05 s).
const SETTLE: Duration = Duration::from_millis(400);

fn model_tick(s: &mut TickStream, pos: Vec3, flags: i32) -> Vec<u8> {
    let look = rsf_proto::generated::unityengine::Vector3 { x: 0.0, y: 0.0, z: 1.0 };
    let t = PlayerTick {
        input_state: Some(Box::new(InputMessage::default())),
        position: pos.proto(),
        model_state: Some(Box::new(ModelState { flags, look_dir: look, water_level: 0.5, ..Default::default() })),
        eye_pos: pos.proto(),
        delta_ms: 100,
        ..Default::default()
    };
    s.encode(&t).unwrap()
}

/// `conn`'s received OnModelState of player `id`.
fn states(h: &Harness, ps: &[Packet], id: u64) -> Vec<ModelState> {
    let name = h.sim.world().resource::<crate::truth::StringPool>().get("OnModelState");
    ps.iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == name && r.entity == id => Some(ModelState::decode(&r.args, rsf_proto::Limits::NONE).unwrap()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_changed_model_state_goes_to_both_players_once() {
    let mut h = Harness::new();
    h.sim.world_mut().resource_mut::<crate::truth::StringPool>().insert("OnModelState", 1_779_218_792);
    h.join(1, 11);
    h.join(2, 22);
    h.advance(NET);
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)];
    let spawn = h.sim.world().get::<crate::entity::Transform>(e).unwrap().position;
    let (mut a, _) = h.wake(1, spawn);
    h.wake(2, spawn);
    // gotcha: `TriggeredAntiHack` (no violation: stamp 0) keeps the old ducked bit for the clock's first second
    h.advance(Duration::from_secs(2));

    let mut out = h.send(1, model_tick(&mut a, spawn, DUCKED | ON_GROUND));
    out.extend(h.advance(SETTLE));
    for conn in [1, 2] {
        let got = states(&h, &packets(&out, conn), A_ID);
        assert_eq!(got.len(), 1, "conn {conn}: {got:?}");
        assert_eq!((got[0].flags, got[0].look_dir.z), (DUCKED | ON_GROUND, 1.0));
        assert_eq!(got[0].water_level, 0.0, "the server's own water level, not the client's");
    }
    assert_eq!(h.sim.world().get::<PlayerShape>(e), Some(&PlayerShape::Ducked));

    let mut out = h.send(1, model_tick(&mut a, spawn, DUCKED | ON_GROUND));
    out.extend(h.advance(SETTLE));
    assert!(states(&h, &packets(&out, 2), A_ID).is_empty(), "unchanged");
}

/// A tick's `mounted` and `sleeping` bits are the server's (`UpdateModelState`).
#[test]
fn a_finalize_overrides_the_clients_server_side_bits() {
    let mut h = Harness::new();
    h.join(1, 11);
    h.advance(NET);
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)];
    let spawn = h.sim.world().get::<crate::entity::Transform>(e).unwrap().position;
    let (mut a, _) = h.wake(1, spawn);
    h.send(1, model_tick(&mut a, spawn, ON_GROUND | 0x200 | 8));
    h.advance(NET);
    let p = h.sim.world().get::<Player>(e).unwrap();
    assert_eq!(p.model_state.flags, ON_GROUND);
    assert!(p.model.tick.is_none());
}

/// A rider who leaves the seat with no tick after it (a disconnect) is saved without the last finalize's bit.
#[test]
fn a_save_takes_mounted_from_the_seat() {
    let mut h = Harness::new();
    h.join(1, 11);
    h.advance(NET);
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)];
    let spawn = h.sim.world().get::<crate::entity::Transform>(e).unwrap().position;
    h.wake(1, spawn);
    h.sim.world_mut().get_mut::<Player>(e).unwrap().model_state.flags = ON_GROUND | 0x200;
    let saved = save(h.sim.world(), e, SaveInfo::disk(0.0, 0)).unwrap();
    assert_eq!(saved.base_player.unwrap().model_state.unwrap().flags, ON_GROUND);
}

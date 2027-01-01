//! A replayed player turret's trigger holds who vanilla recorded, not who stands in ours' (`autoturret::replay::recorded_contents`).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_net::Packet;
use serde_json::json;

use super::harness::packets;
use super::turret_rc::setup;
use crate::clocks::sentry::trigger::{ENTER, HELD};
use crate::entity::antihack::teleport;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::io::{IoState, node_id};
use crate::math::Vec3;
use crate::net::NetCommand;

/// Vanilla sends the aim from InvokeHandler's LateUpdate, after the frame's group updates.
#[test]
fn a_recorded_aim_reaches_a_player_who_came_in_its_frame() {
    let (mut h, player, turret, _) = setup();
    let home = h.sim.world().get::<Transform>(player).unwrap().position;
    let id = h.sim.world().get::<Networkable>(turret).unwrap().id.0;
    let aims = |out: &[NetCommand]| packets(out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.entity == id && r.args.len() == 12)).count();
    let recorded = |w: &mut World| {
        let tt = crate::determinism::start::time(w).to_bits();
        let bits = |v: [f32; 3]| v.map(f32::to_bits);
        let mut pins = SpawnPins::default();
        pins.clocks.recorded = true;
        pins.clocks.turret = serde_json::from_value(json!({id.to_string(): [
            {"tt": tt, "dt": 0.2f32.to_bits(), "aim0": bits([0.0, 0.0, 1.0]), "target0": bits([1.0, 0.0, 0.0])}, {"tt": tt}]}))
        .unwrap();
        w.insert_resource(pins);
    };
    recorded(h.sim.world_mut());
    assert_eq!(aims(&h.advance(Duration::from_millis(50))), 1, "beside it");
    teleport(h.sim.world_mut(), player, Vec3::new(home.x + 1500.0, home.y, home.z));
    // a teleported player's group follows 5 s later
    (0..120).for_each(|_| drop(h.advance(Duration::from_millis(50))));
    recorded(h.sim.world_mut());
    assert_eq!(aims(&h.advance(Duration::from_millis(50))), 0, "nobody there");
    teleport(h.sim.world_mut(), player, home);
    let group = h.sim.world().get::<Networkable>(turret).unwrap().group.unwrap();
    let entered = |out: &[NetCommand]| packets(out, 1).iter().any(|p| matches!(p, Packet::GroupEnter(g) if g.0 == group));
    let came = (0..120).find_map(|_| {
        recorded(h.sim.world_mut());
        Some(h.advance(Duration::from_millis(50))).filter(|out| entered(out))
    });
    assert_eq!(aims(&came.expect("the player is back in the group")), 1, "in the frame of the arrival");
}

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

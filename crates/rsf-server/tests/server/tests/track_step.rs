//! `vehicle::track_step`: a physics step's pinned pose, the messages and the FixedUpdates of its frame.

use std::time::Duration;

use bytes::Bytes;
use rsf_net::{Packet, Payload, RpcMessage};

use super::ballista_fixture::*;
use super::damage_fixture::player;
use super::harness::packets;
use super::invoke_effects::{HELI, ROWBOAT, SEAT, live, spawn};
use super::vehicle_decay_effects::joined;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::net::{ConnId, NetEvent};
use crate::vehicle::Mounted;

/// Longer than a fixed step: every frame of it steps physics.
const FRAME: f64 = 0.07;
/// Under `dismount::SAME_POINT` (ours is kept, not the pin's point) and exact in the coordinates' floats.
const MOVE: f32 = 0.03125;

/// The rider gets off in the frame before whose messages physics moved the gun by `MOVE`, the move stamped `stamp` s
/// after that frame's start; `recorded` is the dismount's pinned point. Where it lands, and the packets.
fn dismount(stamp: f64, recorded: [f32; 3]) -> (Vec3, u64, Vec<Packet>) {
    let mut b = Bal::new();
    b.mount();
    assert!(b.mounted());
    let (p, uid, w) = (player(&b.h, 1), b.gun_id, b.h.sim.world_mut());
    let prefab = w.get::<Networkable>(b.gun).unwrap().prefab_id;
    let Transform { position: at, rotation: rot, .. } = *w.get::<Transform>(b.gun).unwrap();
    let mut pins = SpawnPins::default();
    pins.vehicles.vehicle_tracks = serde_json::from_value(serde_json::json!([{
        "uid": uid, "prefab": prefab, "spawn": [at.x, at.y, at.z],
        "steps": [{ "t": 2.0 * FRAME + stamp, "pos": [at.x + MOVE, at.y, at.z], "rot": [rot.x, rot.y, rot.z] }],
    }]))
    .unwrap();
    pins.vehicles.mounts =
        serde_json::from_value(serde_json::json!({ "7": [{ "t": 2.0 * FRAME, "mounted": false, "pos": recorded }] })).unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);

    b.h.advance(Duration::from_secs_f64(FRAME));
    b.h.now += Duration::from_secs_f64(FRAME);
    let msg = RpcMessage { entity: uid, name_id: crate::vehicle::mount::RPC_WANTS_DISMOUNT, args: vec![] };
    let out = b.h.step(vec![NetEvent::Message { conn: ConnId(1), data: Bytes::from(msg.encode().unwrap()) }]);
    let w = b.h.sim.world();
    assert!(w.get::<Mounted>(p).is_none(), "off the gun");
    (w.get::<Transform>(p).unwrap().position, uid, packets(&out, 1))
}

/// The point ours finds with the gun at rest, by `GetDismountPosition` alone.
fn at_rest() -> Vec3 {
    let mut b = Bal::new();
    b.mount();
    let (p, gun) = (player(&b.h, 1), b.gun);
    crate::vehicle::dismount::dismount_player(b.h.sim.world_mut(), p, gun, None);
    b.h.sim.world().get::<Transform>(p).unwrap().position
}

/// Vanilla's rider lands by the pose the step gave the vehicle, which it sends only after the messages
/// (netids-spawnpins-s15 #24: ForcePositionTo at 23.643 s, the submarine's pose at 23.645 s).
#[test]
fn a_dismount_sees_the_pose_its_frames_step_gave() {
    let rest = at_rest();
    let recorded = [rest.x, rest.y, rest.z];
    let (still, ..) = dismount(1.0, recorded);
    assert_eq!((still.x, still.y, still.z), (rest.x, rest.y, rest.z));
    let (moved, gun, sent) = dismount(0.005, recorded);
    assert_eq!((moved.x - still.x, moved.y, moved.z), (MOVE, still.y, still.z));

    let bytes: Vec<u8> = [moved.x, moved.y, moved.z].iter().flat_map(|v| v.to_le_bytes()).collect();
    let forced = sent.iter().position(|p| matches!(p, Packet::RpcMessage(r) if r.args == bytes)).expect("ForcePositionTo");
    let posed = sent.iter().position(|p| matches!(p, Packet::EntityPosition(e) if e.id == gun)).expect("the gun's pose");
    assert!(forced < posed, "ForcePositionTo {forced}, the pose {posed}");
}

/// How many of a pinned ram's updates a player gets whose bad message comes 4 ms into the window (3 ms on the pins'
/// clock), the update recorded at `at`; they come before the kick.
fn ram_updates_before_a_kick(at: f64) -> usize {
    let mut h = live();
    let pos = Vec3::new(5.0, 1.0, 5.0);
    let p = joined(&mut h);
    let w = h.sim.world_mut();
    let me = w.get::<Networkable>(p).unwrap().id.0;
    let ram = spawn(w, ROWBOAT, pos);
    w.get_mut::<crate::vehicle::Vehicle>(ram).unwrap().kind = crate::vehicle::Kind::BatteringRam;
    let uid = w.get::<Networkable>(ram).unwrap().id.0;
    h.advance(Duration::from_secs(1));
    let mut pins = SpawnPins::default();
    pins.clocks.frame_lag = 0.001;
    pins.vehicles.vehicle_tracks = serde_json::from_value(serde_json::json!([{
        "uid": uid, "prefab": ROWBOAT, "spawn": [pos.x, pos.y, pos.z], "steps": [], "updates": [at],
    }]))
    .unwrap();
    let w = h.sim.world_mut();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);

    h.advance(Duration::from_millis(1)); // the first frame hands the pins out
    assert!(h.sim.world().get::<crate::vehicle::track_pins::UpdatePins>(ram).is_some());
    h.now += Duration::from_millis(3);
    let landed = RpcMessage { entity: me, name_id: crate::entity::rpc_server::ids::ON_PLAYER_LANDED, args: vec![1] };
    let sent = h.send(1, landed.encode().unwrap());
    assert_eq!(super::harness::kicked(&sent, 1).as_deref(), Some("RPC Error in OnPlayerLanded"));
    packets(&sent, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.entity == uid)).count()
}

/// deaths4-sleeperwound-s23 4294#5: a ram's update 0.7 ms before the message that got the player kicked.
#[test]
fn a_pinned_update_of_an_earlier_frame_goes_before_the_message_that_kicks() {
    assert_eq!(ram_updates_before_a_kick(0.002), 1);
    assert_eq!(ram_updates_before_a_kick(0.0035), 0, "the message's own frame sends it after the kick");
}

/// Vanilla's FixedUpdates come before the frame's physics step: a boat past `IsFlipped`'s 0.175 throws its riders off one
/// step after the one that rolled it (clocks5-hunt-s1-tt RHIB 29770: up.y 0.040 at 604.458 s, off at 604.519 s).
#[test]
fn a_flipped_boat_dismounts_at_the_next_fixed_step() {
    let mut h = live();
    let at = Vec3::new(5.0, 1.0, 5.0);
    let p = joined(&mut h);
    let w = h.sim.world_mut();
    let (boat, seat) = (spawn(w, ROWBOAT, at), spawn(w, SEAT, at));
    crate::children::parenting::set_parent(w, seat, Some(boat), 0, true, false);
    let uid = w.get::<Networkable>(boat).unwrap().id.0;
    let mut pins = SpawnPins::default();
    pins.vehicles.vehicle_tracks = serde_json::from_value(serde_json::json!([{
        "uid": uid, "prefab": ROWBOAT, "spawn": [at.x, at.y, at.z],
        "steps": [{ "t": 2.0 * FRAME + 0.005, "pos": [at.x, at.y, at.z], "rot": [0.0, 0.0, 85.0] }],
    }]))
    .unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    crate::vehicle::mount::mount_player(w, p, seat, at);

    let mut frame = || {
        h.advance(Duration::from_secs_f64(FRAME));
        let w = h.sim.world();
        (w.get::<Transform>(boat).unwrap().rotation.z, w.get::<Mounted>(p).is_some())
    };
    assert_eq!([frame(), frame(), frame()], [(0.0, true), (85.0, true), (85.0, false)]);
}

/// How many snapshots of a tracked boat two players (7, 8) get after its recorded step to `viewer`, while ours'
/// last update of it still waits for player 8 (`waits`) or has reached both.
fn snapshots_after_a_step(viewer: u64, waits: bool) -> [usize; 2] {
    let mut h = live();
    let pos = Vec3::new(5.0, 1.0, 5.0);
    joined(&mut h);
    h.join(2, 8);
    h.wake(2, pos);
    let w = h.sim.world_mut();
    let boat = spawn(w, ROWBOAT, pos);
    w.entity_mut(boat).insert(crate::vehicle::track_sends::OwnSend::default());
    let id = w.get::<Networkable>(boat).unwrap().id;
    (0..20).for_each(|_| drop(h.advance(Duration::from_millis(100))));
    let w = h.sim.world_mut();
    if waits {
        let second = crate::entity::admission::viewer_of(w, 8).unwrap();
        w.get_mut::<crate::entity::groups::Subscriber>(second).unwrap().update_queue.add(id);
    }
    crate::vehicle::track_sends::step_send(w, boat, viewer);
    let sent: Vec<_> = (0..10).flat_map(|_| h.advance(Duration::from_millis(100))).collect();
    let of = |p: &Packet| matches!(p, Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == id.0));
    [1, 2].map(|conn| packets(&sent, conn).iter().filter(|p| of(p)).count())
}

/// accept-everyday-v8a #27: the step is ours' own update on its way to that player.
#[test]
fn a_step_to_a_player_ours_update_still_waits_for_is_its_delivery() {
    assert_eq!(snapshots_after_a_step(8, true), [0, 1]);
}

#[test]
fn a_step_no_waiting_update_stands_for_is_a_send_of_its_own() {
    assert_eq!(snapshots_after_a_step(8, false), [1, 1]);
    assert_eq!(snapshots_after_a_step(7, true), [1, 1], "the waiting update is another player's");
    assert_eq!(snapshots_after_a_step(0, true), [1, 1], "the recording doesn't say whose");
}

/// gather8-auto-s12: a saved scrap heli settled 3 cm before anybody joined; its box refused a player vanilla lets pass.
#[test]
fn a_saved_body_that_settled_unseen_stands_where_vanilla_first_shows_it() {
    let mut h = live();
    let w = h.sim.world_mut();
    let heli = spawn(w, HELI, Vec3::new(5.0, 1.0, 5.0));
    let n = w.get::<Networkable>(heli).unwrap();
    let (uid, prefab, group) = (n.id.0, n.prefab_id, n.group);
    let mut pins = SpawnPins::default();
    pins.vehicles.unseen_moves =
        serde_json::from_value(serde_json::json!([{ "uid": uid, "prefab": prefab, "pos": [5.0, 1.03125, 5.0], "rot": [0.0, 90.0, 0.0], "group": group }])).unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    h.advance(Duration::from_secs_f64(FRAME));
    let tf = h.sim.world().get::<Transform>(heli).unwrap();
    assert_eq!((tf.position.y, tf.rotation.y), (1.03125, 90.0));
}

/// Every hovering step's force resets the wake counter to 0.4 s and the step takes one `fixedDeltaTime` off it.
#[test]
fn a_pinned_helicopter_hovering_stays_awake() {
    let mut h = live();
    let w = h.sim.world_mut();
    let heli = spawn(w, HELI, Vec3::new(5.0, 1.0, 5.0));
    w.entity_mut(heli).remove::<crate::vehicle::engine::Engine>().insert(crate::vehicle::track::Track::default());
    crate::base::flags::set(w, heli, crate::base::flags::ON, true);
    let mut asleep = || {
        h.advance(Duration::from_secs_f64(FRAME));
        crate::vehicle::engine::pinned_wake::is_sleeping(h.sim.world(), heli)
    };
    let seen: Vec<_> = (0..20).map(|_| asleep()).collect();
    assert_eq!(seen[1..], [Some(false); 19]);
}

//! A replay's recorded NPC that ours spawns itself (`npc::pins::own_spawned`, `yield_to_own`).

use serde_json::{Value, json};

use super::harness::{Harness, packets};
use super::npc_player_data::{KEEPER, SCIENTIST, VANILLA, harness, seen, spawn_npc, vanilla};
use crate::animal::puppet::is_puppet;
use crate::entity::inventory::UPDATED_ITEM_CONTAINER;
use crate::entity::spawn::create_entity;
use crate::entity::{NetId, NetIds, NetIndex, Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

const PINNED: u64 = 24_905;

/// A replay whose recording saw keeper [`PINNED`] (a child of `parent`) spawn, ours' next id being `next`.
fn replayed(parent: u64, next: u64) -> Harness {
    let mut h = harness();
    pin(&mut h, json!({"uid": PINNED, "prefab": KEEPER, "parent": parent, "snapshot": VANILLA}), next);
    h
}

fn pin(h: &mut Harness, npc: Value, next: u64) {
    let w = h.sim.world_mut();
    let mut pins = SpawnPins::default();
    // tools/replay lists an NPC a viewer saw move in both sections, with the same track
    pins.animals = serde_json::from_value(json!({"pins": [{"uid": npc["uid"], "track": npc.get("track").cloned().unwrap_or_else(|| json!([]))}]})).unwrap();
    pins.npcs = serde_json::from_value(json!([npc])).unwrap();
    w.insert_resource(pins);
    crate::npc::spawn::init(w);
    crate::animal::puppet::init(w);
    assert!(is_puppet(w, PINNED));
    let mut ids = w.resource_mut::<NetIds>();
    ids.take_next_as(next - 1);
    if ids.last() < next - 1 {
        ids.take();
    }
    ids.rewind(next - 1);
}

/// Ours' own spawn of an AI's NPC gives its loadout: of the recorded container RPCs, the spawn frame's go, a later one stays.
#[test]
fn a_pinned_ai_npcs_spawn_containers_are_ours() {
    let mut h = harness();
    let me = super::damage_fixture::player(&h, 1);
    let at = h.sim.world().get::<Transform>(me).unwrap().position;
    h.wake(1, at);
    let group = h.sim.world().get::<Networkable>(me).unwrap().group.unwrap();
    let (pos, rot) = ([at.x, at.y, at.z - 4.0], [0.0; 3]);
    let step = |t: f64, tt: f32| json!({"t": t, "tt": tt, "pos": pos, "rot": rot, "group": group});
    let rpc = |t: f64, tt: f32, args: &str| json!({"t": t, "tt": tt, "name": UPDATED_ITEM_CONTAINER, "args": args});
    let rpcs = [rpc(0.1, 71.0, "0801"), rpc(0.1, 71.0, "0802"), rpc(1.0, 71.9, "0803")];
    pin(&mut h, json!({"uid": PINNED, "prefab": SCIENTIST, "snapshot": VANILLA, "track": [step(0.1, 71.0), step(1.0, 71.9)], "rpcs": rpcs}), PINNED);
    let w = h.sim.world_mut();
    crate::animal::puppet::start_clock(w);
    let ours = create_entity(w, SCIENTIST, Vec3::new(at.x, at.y, at.z - 4.0), Vec3::ZERO).unwrap();
    assert_eq!(w.get::<Networkable>(ours).unwrap().id, NetId(PINNED));
    let mut got = Vec::new();
    for _ in 0..20 {
        let out = h.advance(std::time::Duration::from_millis(100));
        got.extend(packets(&out, 1).into_iter().filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER && r.entity == PINNED && r.args.len() == 2 => Some(r.args[1]),
            _ => None,
        }));
    }
    assert_eq!(got, [3]);
}

/// Vanilla's keeper and ours' take the same id of the one sequence: one entity, ours', its items' ids vanilla's.
#[test]
fn a_pinned_keeper_goes_when_ours_spawns_it() {
    let mut h = replayed(0, PINNED);
    let w = h.sim.world_mut();
    let pin = w.resource::<NetIndex>().0[&NetId(PINNED)];
    let ours = spawn_npc(w, KEEPER);
    assert_eq!(w.get::<Networkable>(ours).unwrap().id, NetId(PINNED));
    assert_eq!(w.resource::<NetIndex>().0[&NetId(PINNED)], ours);
    assert!(w.get_entity(pin).is_err() && !is_puppet(w, PINNED));
    let ids = |m: ProtoEntity| m.base_player.unwrap().inventory.unwrap().inv_wear.unwrap().contents.iter().map(|i| i.uid.0).collect::<Vec<_>>();
    assert_eq!(ids(seen(w, ours, 1.0)), ids(vanilla()));
}

/// One vanilla spawned inside the window: only its ids are known until then, and it stands unseen until its first step.
#[test]
fn a_pin_spawned_in_the_window_is_placed_at_its_time() {
    let mut h = harness();
    pin(&mut h, json!({"uid": PINNED, "prefab": KEEPER, "snapshot": VANILLA, "at": 1.0}), PINNED - 1);
    let w = h.sim.world_mut();
    crate::animal::puppet::start_clock(w);
    let placed = |h: &Harness| h.sim.world().resource::<NetIndex>().0.get(&NetId(PINNED)).copied();
    assert!(!w.resource::<NetIds>().free(NetId(PINNED)));
    h.advance(std::time::Duration::from_millis(900));
    assert!(placed(&h).is_none());
    h.advance(std::time::Duration::from_millis(200));
    let e = placed(&h).unwrap();
    let w = h.sim.world();
    assert_eq!(w.get::<Networkable>(e).unwrap().group, Some(crate::entity::visibility::LIMBO_GROUP));
    assert!(w.get::<crate::entity::saved::LimitNetworking>(e).is_some());
    assert!(w.resource::<NetIds>().last() < PINNED);
}

/// Ours spawns it before its pin's time: one entity, ours', under the same ids.
#[test]
fn a_pin_spawned_in_the_window_yields_to_ours() {
    let mut h = harness();
    pin(&mut h, json!({"uid": PINNED, "prefab": KEEPER, "snapshot": VANILLA, "at": 1.0}), PINNED);
    let w = h.sim.world_mut();
    crate::animal::puppet::start_clock(w);
    let ours = spawn_npc(w, KEEPER);
    assert_eq!(w.get::<Networkable>(ours).unwrap().id, NetId(PINNED));
    h.advance(std::time::Duration::from_millis(1500));
    assert_eq!(h.sim.world().resource::<NetIndex>().0[&NetId(PINNED)], ours);
}

/// A keeper pinned under a shop the window built was never placed: its recorded sends stop all the same.
#[test]
fn a_pin_without_an_entity_stops_when_ours_spawns_it() {
    let mut h = replayed(9_999_999, PINNED);
    let w = h.sim.world_mut();
    assert!(!w.resource::<NetIndex>().0.contains_key(&NetId(PINNED)));
    let ours = spawn_npc(w, KEEPER);
    assert_eq!(w.get::<Networkable>(ours).unwrap().id, NetId(PINNED));
    assert!(!is_puppet(w, PINNED));
}

/// Another keeper of the same prefab, or another prefab under the id, is another NPC: the pin stays.
#[test]
fn a_pin_stays_for_another_npc() {
    for (prefab, next) in [(KEEPER, PINNED - 1), (SCIENTIST, PINNED)] {
        let mut h = replayed(0, next);
        let w = h.sim.world_mut();
        let pin = w.resource::<NetIndex>().0[&NetId(PINNED)];
        let ours = spawn_npc(w, prefab);
        assert_ne!(w.get::<Networkable>(ours).unwrap().id, NetId(PINNED));
        assert!(w.get_entity(pin).is_ok() && is_puppet(w, PINNED));
    }
}

//! `GestureDoor` (the bar doors) pushed and kicked, `DoorOneWayHandOpen`, and a door controller paired by its command.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::base_harness::*;
use super::building::id_of;
use super::building_fixture::DOOR;
use super::building_harness::Builder;
use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::held_tools::{call, content_with};
use crate::base::door::RPC_OPEN_DOOR;
use crate::base::flags::{BUSY, LOCKED, ON, OPEN, set};
use crate::base::gesture_door::RPC_SERVER_KICK;
use crate::truth::Prefabs;
use crate::truth::base_fields::{DoorFields, GestureDoorFields};
use crate::truth::scriptables::Scriptables;

const START: u32 = 7_100_301;
const PUSH: u32 = 1_901_974_880;
const KICK: u32 = 146_396_476;

fn gesture(id: u32, duration: f32) -> Value {
    json!({"gestureId": id, "convarName": "g", "duration": duration, "animationType": "OneShot", "gestureType": "Player",
        "actionType": "None", "playerModelLayer": "UpperBody", "hideInWheel": true, "canDuckDuringGesture": false,
        "hasMultiplayerInteraction": false, "forceUnlock": true, "dlcItem": null, "inventoryItem": null})
}

fn a_door(patch: impl Fn(&mut DoorFields)) -> (Builder, u64) {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    let w = b.h.sim.world_mut();
    w.resource_mut::<crate::truth::StringPool>().insert("Client_StartGesture", START);
    let mut prefabs = w.resource_mut::<Prefabs>();
    patch(prefabs.get_mut(DOOR).unwrap().fields.base.door.as_mut().unwrap());
    let all = json!({"GestureConfig:Push": gesture(PUSH, 1.0), "GestureConfig:Kick": gesture(KICK, 1.7)});
    prefabs.scriptables = Arc::new(Scriptables::from_json(&all.to_string()).unwrap());
    stand(&mut b, 1, out);
    (b, id_of(&d))
}

fn bar_door() -> (Builder, u64) {
    let (mut b, id) = a_door(|d| {
        d.gesture = Some(GestureDoorFields {
            push: Some("GestureConfig:Push".into()),
            kick: Some("GestureConfig:Kick".into()),
            push_delay: 0.25,
            kick_delay: 0.5,
            weapon_delay: 0.2,
        });
    });
    empty_hands(&mut b);
    (b, id)
}

fn empty_hands(b: &mut Builder) {
    let p = b.player();
    crate::entity::inventory::update_active_item(b.h.sim.world_mut(), p, 0);
}

fn gestures(ps: &[rsf_net::Packet]) -> Vec<u32> {
    ps.iter().filter_map(|p| match p {
        rsf_net::Packet::RpcMessage(r) if r.name_id == START => r.args.first_chunk().map(|a| u32::from_le_bytes(*a)),
        _ => None,
    }).collect()
}

fn is_open(b: &Builder, id: u64) -> bool {
    world_flags(b, id) & OPEN != 0
}

#[test]
fn a_push_opens_the_bar_door_a_quarter_second_after_its_gesture() {
    let (mut b, id) = bar_door();
    let ps = rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(gestures(&ps), [PUSH]);
    assert!(!is_open(&b, id), "0.2 s on");
    let ps = advance(&mut b, 100);
    assert!(is_open(&b, id));
    assert_eq!(last_of(&ps, id).map(|s| flags_of(&s) & (OPEN | BUSY)), Some(OPEN | BUSY));
}

#[test]
fn a_kick_takes_longer_and_the_next_push_is_a_push_again() {
    let (mut b, id) = bar_door();
    assert_eq!(gestures(&rpc(&mut b, id, RPC_SERVER_KICK, Vec::new())), [KICK]);
    assert_eq!(gestures(&rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new())), [0; 0], "already opening");
    assert!(!is_open(&b, id), "0.4 s on");
    advance(&mut b, 150);
    assert!(is_open(&b, id));

    advance(&mut b, 3000);
    rpc(&mut b, id, crate::base::door::RPC_CLOSE_DOOR, Vec::new());
    advance(&mut b, 3000);
    assert_eq!(gestures(&rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new())), [PUSH]);
}

#[test]
fn a_held_item_delays_it_and_a_refused_kick_is_kept_for_the_next_opening() {
    let (mut b, id) = bar_door();
    let door = super::privilege::entity(&b, id).unwrap();
    set(b.h.sim.world_mut(), door, LOCKED, true);
    assert_eq!(gestures(&rpc(&mut b, id, RPC_SERVER_KICK, Vec::new())), [0; 0]);
    set(b.h.sim.world_mut(), door, LOCKED, false);
    b.hold("building.planner");
    assert_eq!(gestures(&rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new())), [KICK]);
    advance(&mut b, 400);
    assert!(!is_open(&b, id), "0.5 s and the item's 0.2 s");
    advance(&mut b, 250);
    assert!(is_open(&b, id));
}

#[test]
fn a_plain_door_cannot_be_kicked() {
    let (mut b, id) = a_door(|_| {});
    rpc(&mut b, id, RPC_SERVER_KICK, Vec::new());
    advance(&mut b, 1000);
    assert!(!is_open(&b, id));
}

#[test]
fn a_one_way_door_closes_itself() {
    let (mut b, id) = a_door(|d| d.auto_close = Some(5.0));
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert!(is_open(&b, id));
    advance(&mut b, 4600);
    assert!(is_open(&b, id));
    advance(&mut b, 400);
    assert!(!is_open(&b, id));
}

const PLAIN: u32 = 0x7713_0001;
const CONTROLLER: u32 = 0x7713_0002;

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    let door = json!(["Door", "AnimatedBuildingBlock", "StabilityEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"]);
    let controller = json!(["CustomDoorManipulator", "DoorManipulator", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"]);
    for (id, chain) in [(PLAIN, door), (CONTROLLER, controller)] {
        entities.push(json!({"prefabID": id, "path": format!("assets/test/{id:x}.prefab"), "type": chain[0], "typeChain": chain, "flags": 0,
            "fields": {"startHealth": 100.0, "ioType": "Electric", "inputs": [], "outputs": []}}));
        components.push(json!({"prefabID": id, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [],
            "bounds": {"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.2, "y": 0.2, "z": 0.2}}}));
    }
}

fn controller() -> (Fight, Entity, Entity) {
    let mut f = Fight::with(content_with(add_prefabs));
    let p = f.a_pos;
    let w = f.h.sim.world_mut();
    let at = crate::math::Vec3::new(p.x, p.y, p.z + 1.0);
    let door = spawn(w, PLAIN, at, None);
    let c = spawn(w, CONTROLLER, at, Some(door));
    (f, door, c)
}

fn paired(f: &Fight, c: Entity) -> bool {
    crate::deployable::ctx::has(f.h.sim.world(), c, ON)
}

#[test]
fn a_door_controller_pairs_with_the_door_it_sits_on() {
    let (mut f, _, c) = controller();
    assert!(!paired(&f, c));
    let target = id(f.h.sim.world(), c);
    call(&mut f, target, "CustomDoorManipulator.RPC_DoPair", vec![]);
    assert!(paired(&f, c));
}

/// The deploy itself needs the planner's sockets: `on_deployed` is what `building::build` calls.
#[test]
fn a_deployed_door_controller_pairs_a_quarter_second_later() {
    let (mut f, door, c) = controller();
    let a = player(&f.h, 1);
    crate::io::door::on_deployed(f.h.sim.world_mut(), c, Some(door), a);
    f.wait(0.15);
    assert!(!paired(&f, c));
    f.wait(0.2);
    assert!(paired(&f, c));
}

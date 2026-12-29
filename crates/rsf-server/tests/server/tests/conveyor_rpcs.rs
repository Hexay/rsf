//! What an industrial conveyor tells the players: a bare protobuf, no length before it.

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::IndustrialConveyorTransfer as Transfer;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{call, content_with};
use crate::base::flags::{self, ON};
use crate::io::industrial::{conveyor::Conveyor, conveyor_frames::send_transfer};
use crate::math::Vec3;

const CONVEYOR: u32 = 0x7712_0001;
const BUFFER_INFO: u32 = 0x7712_0101;
const TRANSFER: u32 = 0x7712_0102;

fn add_prefab(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    entities.push(json!({"prefabID": CONVEYOR, "path": "assets/test/industrialconveyor.prefab", "type": "IndustrialConveyor", "flags": 0,
        "typeChain": ["IndustrialConveyor", "IndustrialEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0}}));
    components.push(json!({"prefabID": CONVEYOR, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [],
        "bounds": {"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.5, "y": 0.5, "z": 0.2}}}));
}

fn fixture() -> (Fight, Entity) {
    let mut content = content_with(add_prefab);
    content.truth.pool.insert("Client_ReceiveBufferInfo", BUFFER_INFO);
    content.truth.pool.insert("ReceiveItemTransferDetails", TRANSFER);
    let mut f = Fight::with(content);
    player(&f.h, 1);
    let p = f.a_pos;
    let w = f.h.sim.world_mut();
    let conveyor = spawn(w, CONVEYOR, Vec3::new(p.x, p.y, p.z + 1.0), None);
    w.entity_mut(conveyor).insert(Conveyor::default());
    flags::set(w, conveyor, ON, true);
    (f, conveyor)
}

fn heard(ps: &[Packet], rpc: u32) -> Vec<Vec<u8>> {
    ps.iter().filter_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == rpc => Some(r.args.clone()),
        _ => None,
    }).collect()
}

#[test]
fn a_conveyor_without_filters_answers_with_an_empty_list() {
    let (mut f, conveyor) = fixture();
    let target = id(f.h.sim.world(), conveyor);
    let cmds = call(&mut f, target, "IndustrialConveyor.Server_RequestUpToDateFilters", vec![]);
    assert_eq!(heard(&packets(&cmds, 1), BUFFER_INFO), [Vec::<u8>::new()]);
}

#[test]
fn a_transfer_is_sent_as_the_bare_message() {
    let (mut f, conveyor) = fixture();
    let t = Transfer { input_entities: vec![NetworkableId(7)], output_entities: vec![NetworkableId(8)], ..Default::default() };
    send_transfer(f.h.sim.world_mut(), conveyor, &t);
    let cmds = f.h.step(vec![]);
    assert_eq!(heard(&packets(&cmds, 1), TRANSFER), [t.to_bytes().unwrap()]);
}

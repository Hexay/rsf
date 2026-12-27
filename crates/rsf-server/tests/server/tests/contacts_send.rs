//! A contacts send with vanilla's recorded `ToProto` reads (`notify::contacts_clock`).

use rsf_net::{NetReader, Packet, Payload, RpcMessage};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{
    RelationshipManager, RelationshipManagerPlayerRelationshipInfo, RelationshipManagerPlayerRelationships,
};

use super::harness::*;
use super::lock_code_secrets::loaded;
use crate::gather::pins::SpawnPins;
use crate::notify::contacts::RELATIONSHIP_MANAGER_PREFAB;
use crate::truth::StringPool;

const A: u64 = 76561198000000011;
const B: u64 = 76561198000000012;
const MANAGER: u64 = 6105;
const CONTACTS: u32 = 1;
const SEND_FRESH_CONTACTS: u32 = 2_178_173_141;

/// The `timeSinceSeen` values conn 1 hears back for its `SERVER_SendFreshContacts`.
fn ask(h: &mut Harness) -> Vec<f32> {
    let out = h.send(1, RpcMessage { entity: MANAGER, name_id: SEND_FRESH_CONTACTS, args: Vec::new() }.encode().unwrap());
    let sent = packets(&out, 1).into_iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == CONTACTS => Some(r.args),
        _ => None,
    });
    let msg = NetReader::new(&sent.unwrap()).proto::<RelationshipManagerPlayerRelationships>(Limits::rpc()).unwrap();
    msg.relations.iter().map(|r| r.time_since_seen).collect()
}

#[test]
fn a_replayed_send_reads_vanillas_realtimes() {
    let info = RelationshipManagerPlayerRelationshipInfo { player_id: B, r#type: 1, time_since_seen: 2.0, ..Default::default() };
    let saved = RelationshipManagerPlayerRelationships { player_id: A, relations: vec![info] };
    let mut h = loaded(&[(MANAGER, RELATIONSHIP_MANAGER_PREFAB, "RelationshipManager")], |_, e| {
        e.relationship_manager = Some(Box::new(RelationshipManager { relationships: vec![saved.clone()], ..Default::default() }));
    });
    h.sim.world_mut().resource_mut::<StringPool>().insert("CLIENT_RecieveLocalRelationships", CONTACTS);
    h.join(1, A);
    h.sim.world_mut().insert_resource(SpawnPins::default());
    let first = pinned_ask(&mut h, &[1000.0]);
    assert!(first > 900.0, "{first}");
    assert_eq!(pinned_ask(&mut h, &[1000.5]) - first, 0.5);
    assert!(pinned_ask(&mut h, &[1000.0, 1000.0]) < 100.0, "a record of another relation count is not this send's");
}

/// [`ask`] past the RPC's one call per second, with a record of a send now that read `rts`.
fn pinned_ask(h: &mut Harness, rts: &[f32]) -> f32 {
    h.advance(std::time::Duration::from_millis(2500));
    let tt = crate::determinism::start::time(h.sim.world()).to_bits();
    let bits: Vec<u32> = rts.iter().map(|r| r.to_bits()).collect();
    let sends = serde_json::json!({ A.to_string(): [{ "t": 0.0, "tt": tt, "rts": bits }] });
    h.sim.world_mut().resource_mut::<SpawnPins>().clocks.send_seen = serde_json::from_value(sends).unwrap();
    ask(h)[0]
}

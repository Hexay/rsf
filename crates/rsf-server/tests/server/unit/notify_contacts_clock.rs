use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseNetworkable, Entity as ProtoEntity, RelationshipManager, RelationshipManagerPlayerRelationshipInfo,
    RelationshipManagerPlayerRelationships,
};
use rsf_server::determinism::start::{self, StartFrame};
use rsf_server::entity::save::SaveInfo;
use rsf_server::notify::{contacts, contacts_save};
use rsf_server::sim::{RealTimeSkew, SimTime};

const MANAGER: u64 = 1;

fn manager(time_since_seen: f32) -> RelationshipManager {
    let info = RelationshipManagerPlayerRelationshipInfo { player_id: 8, time_since_seen, ..Default::default() };
    RelationshipManager {
        relationships: vec![RelationshipManagerPlayerRelationships { player_id: 7, relations: vec![info] }],
        ..Default::default()
    }
}

fn saved_time_since_seen(w: &World, info: SaveInfo) -> f32 {
    let mut msg = ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(MANAGER), ..Default::default() })),
        relationship_manager: Some(Box::default()),
        ..Default::default()
    };
    contacts_save::save(w, info, &mut msg);
    msg.relationship_manager.unwrap().relationships[0].relations[0].time_since_seen
}

/// A lockstep save of a manager loaded this frame writes its `timeSinceSeen` back: `lastSeenTime`
/// and the save's realtime both run on `Time.time` from the start frame, not `SimTime` from boot.
#[test]
fn load_then_save_round_trips_under_lockstep() {
    let mut w = World::new();
    w.insert_resource(SimTime { now: Duration::from_secs(100), frame: 50, delta: 0.03125, ..Default::default() });
    w.insert_resource(StartFrame { frame: 10, dt: 0.03125 });
    w.insert_resource(RealTimeSkew(5.0));
    contacts::load(&mut w, MANAGER, &manager(2.0));
    let info = SaveInfo::disk(start::time(&w), 50);
    assert_eq!(saved_time_since_seen(&w, info), 2.0);
}

/// Off lockstep both clocks are `SimTime`'s.
#[test]
fn load_then_save_round_trips_off_lockstep() {
    let mut w = World::new();
    w.insert_resource(SimTime { now: Duration::from_secs(100), frame: 50, delta: 0.03125, ..Default::default() });
    w.insert_resource(RealTimeSkew(5.0));
    contacts::load(&mut w, MANAGER, &manager(2.0));
    assert_eq!(saved_time_since_seen(&w, SaveInfo::disk(100.0, 50)), 2.0);
}

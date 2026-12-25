//! `+rsf.save`: a synthetic vanilla save restored, networked on subscribe, trees streamed.

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseEntity, BaseNetworkable, BaseResource, Entity as ProtoEntity, ParentInfo, Spawnable,
    StorageBox, TreeList,
};

use super::harness::*;
use crate::entity::saved::LoadReport;
use crate::entity::trees::{CLIENT_RECEIVE_TREES, SERVER_REQUEST_TREES};
use crate::entity::visibility::{LIMBO_GROUP, NetworkRange, VisibilityGrid};
use crate::entity::{NetId, NetIds};
use crate::math::Vec3;
use crate::sim::Content;
use crate::testing::{synthetic_map, synthetic_truth};
use crate::truth::{PrefabInfo, Prefabs};
use crate::world::map::from_bytes;
use crate::world::sav::{SAVE_PROTOCOL, from_bytes as sav_from_bytes};
use crate::world::spawn::find_spawn_point;

const ORE: u32 = 11;
const TREE: u32 = 12;
const BARREL: u32 = 13;
const CAR: u32 = 14;
const SEAT: u32 = 15;
const ROCK_ENTITY: u32 = 3_940_068_399;
const TREE_MANAGER: u32 = 1_308_421_945;
const NET_GLOBAL: u32 = 3_337_594_668;

fn prefabs() -> Prefabs {
    let p = |id, t: &str, chain: &[&str], hp| PrefabInfo {
        id,
        path: format!("assets/test/{t}.prefab"),
        type_name: t.into(),
        chain: chain.iter().map(|s| (*s).to_owned()).collect(),
        start_health: hp,
        ..Default::default()
    };
    let mut infos = vec![
        p(
            ORE,
            "OreResourceEntity",
            &[
                "OreResourceEntity",
                "StagedResourceEntity",
                "ResourceEntity",
                "BaseEntity",
            ],
            Some(500.0),
        ),
        p(
            TREE,
            "TreeEntity",
            &["TreeEntity", "ResourceEntity", "BaseEntity"],
            Some(1000.0),
        ),
        p(
            BARREL,
            "LootContainer",
            &[
                "LootContainer",
                "StorageContainer",
                "DecayEntity",
                "BaseCombatEntity",
                "BaseEntity",
            ],
            Some(50.0),
        ),
        p(
            CAR,
            "ModularCar",
            &["ModularCar", "BaseVehicle", "BaseMountable", "BaseEntity"],
            None,
        ),
        p(
            SEAT,
            "BaseVehicleSeat",
            &["BaseVehicleSeat", "BaseMountable", "BaseEntity"],
            None,
        ),
        p(
            NET_GLOBAL,
            "GlobalNetworkHandler",
            &["GlobalNetworkHandler", "BaseEntity"],
            None,
        ),
    ];
    infos.extend(synthetic_truth().prefabs.get(ROCK_ENTITY).cloned());
    infos.extend(synthetic_truth().prefabs.get(TREE_MANAGER).cloned());
    Prefabs::new(infos)
}

/// The spawn cell of the harness map: what a joining player subscribes to first.
pub(super) fn spawn_group() -> (Vec3, u32) {
    let map = from_bytes(&synthetic_map(SIZE, -20.0, 30.0), SEED).unwrap();
    let pos = find_spawn_point(&map.height, (0.0, 0.0));
    let g = VisibilityGrid::vanilla().group_id(pos, pos.y, NetworkRange::Medium);
    (pos, g)
}

pub(super) fn ent(uid: u64, prefab: u32, group: u32, pos: Vec3) -> ProtoEntity {
    ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable {
            uid: NetworkableId(uid),
            group,
            prefab_id: prefab,
        })),
        base_entity: Some(Box::new(BaseEntity {
            pos: pos.proto(),
            ..Default::default()
        })),
        spawnable: Some(Box::new(Spawnable::default())),
        ..Default::default()
    }
}

pub(super) fn sav_bytes(ents: &[ProtoEntity]) -> Vec<u8> {
    let mut out = b"SAVR".to_vec();
    out.push(b'D');
    out.extend_from_slice(&1_700_000_000i32.to_le_bytes());
    out.extend_from_slice(&SAVE_PROTOCOL.to_le_bytes());
    for e in ents {
        let b = e.to_bytes().unwrap();
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(&b);
    }
    out
}

fn harness() -> Harness {
    let (pos, g) = spawn_group();
    let mut ore = ent(5000, ORE, g, pos);
    ore.resource = Some(Box::new(BaseResource {
        stage: 2,
        health: 120.0,
    }));
    let mut barrel = ent(5002, BARREL, g, pos);
    barrel.storage_box = Some(Box::new(StorageBox::default()));
    let mut seat = ent(5004, SEAT, g, Vec3::ZERO);
    seat.parent = Some(Box::new(ParentInfo {
        uid: NetworkableId(5003),
        bone: 0,
    }));
    let ents = [
        ent(1025, NET_GLOBAL, 0, Vec3::ZERO),
        ent(1030, TREE_MANAGER, 0, Vec3::ZERO),
        ore,
        ent(5001, TREE, g, pos),
        barrel,
        ent(5003, CAR, g, pos),
        seat,
        ent(5005, ROCK_ENTITY, LIMBO_GROUP, Vec3::ZERO),
        ent(5006, 999, g, pos),
    ];
    let mut truth = synthetic_truth();
    truth.prefabs = prefabs();
    let save = Some(sav_from_bytes(&sav_bytes(&ents)).unwrap());
    let content = Content {
        truth,
        save,
        ..Default::default()
    };
    Harness::with_content(|_| {}, content)
}

pub(super) fn entities(ps: &[Packet]) -> Vec<ProtoEntity> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::Entities(e) => Some(e.entity.clone()),
            _ => None,
        })
        .collect()
}

pub(super) fn uid(e: &ProtoEntity) -> u64 {
    e.base_networkable.as_ref().map_or(0, |b| b.uid.0)
}

#[test]
fn save_restores_simulated_types_and_defers_the_rest() {
    let h = harness();
    let w = h.sim.world();
    let r = w.resource::<LoadReport>();
    assert_eq!(r.total_spawned(), 8, "{:?}", r.spawned);
    // Vehicles and their seats are restored (docs/server/VEHICLES.md).
    assert_eq!(r.spawned.get("ModularCar"), Some(&1));
    assert_eq!(r.spawned.get("BaseVehicleSeat"), Some(&1));
    assert_eq!(r.total_deferred(), 0, "{:?}", r.deferred);
    assert_eq!(r.unknown_prefab, 1);
}

#[test]
fn register_uid_keeps_the_highest() {
    let mut ids = NetIds::default();
    ids.register(NetId(5006));
    ids.register(NetId(2000));
    assert_eq!(ids.take(), NetId(5007));
}

#[test]
fn restored_entities_are_snapshotted_on_subscribe_in_network_form() {
    let mut h = harness();
    let ps = packets(&h.join(1, 7), 1);
    let sent = entities(&ps);
    let by_uid = |u| sent.iter().find(|e| uid(e) == u);
    let ore = by_uid(5000).expect("ore");
    assert_eq!(
        ore.resource.as_deref(),
        Some(&BaseResource {
            stage: 0,
            health: 500.0
        })
    );
    assert!(ore.spawnable.is_none(), "spawnable is disk-only");
    assert!(by_uid(5001).expect("tree").resource.is_none());
    assert!(by_uid(5002).expect("barrel").storage_box.is_none());
    let car = by_uid(5003).expect("restored vehicle");
    assert!(car.base_vehicle.is_none(), "baseVehicle is disk-only");
    assert!(by_uid(5004).is_some(), "its seat");
    assert!(by_uid(5005).is_none(), "limitNetworking: no parent player");
    assert!(by_uid(1025).is_some(), "the restored net_global");
    let own = sent.iter().find(|e| e.base_player.is_some()).map(uid);
    // The unknown-prefab record (5006) is never created, so its uid is not registered; the
    // barrel saved without contents takes 5006 for its inventory (CreateInventory(giveUID)).
    assert_eq!(own, Some(5007), "the player takes the next id");
}

#[test]
fn tree_request_streams_the_cell_once() {
    let mut h = harness();
    h.join(1, 7);
    let ask = || {
        RpcMessage {
            entity: 1030,
            name_id: SERVER_REQUEST_TREES,
            args: Vec::new(),
        }
        .encode()
        .unwrap()
    };
    let trees: Vec<TreeList> = packets(&h.send(1, ask()), 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == CLIENT_RECEIVE_TREES && r.entity == 1030 => {
                TreeList::decode(&r.args, rsf_proto::Limits::NONE).ok()
            }
            _ => None,
        })
        .collect();
    assert_eq!(trees.len(), 1);
    assert_eq!(trees[0].trees.len(), 1);
    assert_eq!(
        (trees[0].trees[0].net_id.0, trees[0].trees[0].prefab_id),
        (5001, TREE)
    );
    let again = packets(&h.send(1, ask()), 1);
    assert!(
        again.iter().all(|p| !matches!(p, Packet::RpcMessage(_))),
        "CallsPerSecond(0)"
    );
}

#[test]
fn sav_framing_is_checked() {
    assert!(sav_from_bytes(b"SAVX").is_err());
    let mut b = sav_bytes(&[]);
    let at = b.len() - 4;
    b[at..].copy_from_slice(&288u32.to_le_bytes());
    assert!(sav_from_bytes(&b).is_err(), "old protocol");
    let mut b = sav_bytes(&[ent(1, ORE, 0, Vec3::ZERO)]);
    b.truncate(b.len() - 1);
    assert!(sav_from_bytes(&b).is_err(), "truncated record");
}

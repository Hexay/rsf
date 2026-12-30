//! What a client gets of a car's and boat's code lock: snapshot and update, a stranger and a whitelisted player.

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, ModularCar, PlayerBoat, SteeringWheel};

use super::harness::*;
use super::saved::{ent, entities, sav_bytes, spawn_group, uid};
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetworkDirty, Networkable};
use crate::sim::Content;
use crate::testing::synthetic_truth;
use crate::truth::base_fields::BaseFields;
use crate::truth::{PrefabInfo, Prefabs};
use crate::vehicle::modular_car::lock::try_set_new_code;
use crate::world::sav::from_bytes;

const CODE: &str = "7391";
const NEW_CODE: &str = "4826";
const CAR: u64 = 5003;
const WHEEL: u64 = 5004;
pub(super) const FRIEND: u64 = 7;
pub(super) const STRANGER: u64 = 8;
const LOCKED: [(u64, u32, &str); 3] = [(CAR, 14, "ModularCar"), (WHEEL, 15, "SteeringWheel"), (5005, 16, "PlayerBoat")];

/// Vanilla's base class of each class the tests load; the rest are `BaseEntity`s.
const BASES: &[(&str, &str)] = &[
    ("ContainerCorpse", "ConstructableEntity"), ("ConstructableEntity", "StorageContainer"), ("StorageContainer", "DecayEntity"),
    ("DecayEntity", "BaseCombatEntity"), ("StaticRespawnArea", "SleepingBag"), ("SleepingBag", "DecayEntity"), ("DeliveryDrone", "Drone"),
    ("Drone", "RemoteControlEntity"), ("RemoteControlEntity", "BaseCombatEntity"), ("DisplayingBoxStorage", "BoxStorage"),
    ("BoxStorage", "StorageContainer"), ("CommandBlock", "IOEntity"), ("IOEntity", "DecayEntity"), ("ComputerStation", "BaseMountable"),
    ("BaseMountable", "BaseCombatEntity"), ("LockedByEntCrate", "LootContainer"), ("LootContainer", "StorageContainer"),
    ("MountedWeapon", "StorageContainer"), ("KeyLock", "BaseLock"), ("CodeLock", "BaseLock"), ("SmartAlarm", "AppIOEntity"),
    ("AppIOEntity", "IOEntity"), ("WhitelistLootContainer", "LootContainer"), ("BuriedItems", "PointEntity"), ("DeepSeaManager", "PointEntity"),
    ("SatelliteControlComputer", "BaseMountable"), ("OilSwitchBroadcast", "IOEntity"), ("Sprinkler", "IOEntity"),
    ("MonumentBlocker", "StagedResourceEntity"), ("StagedResourceEntity", "ResourceEntity"), ("BoatBuildingBlock", "BuildingBlock"),
    ("BuildingBlock", "StabilityEntity"), ("StabilityEntity", "DecayEntity"), ("IndustrialCrafter", "IndustrialEntity"),
    ("IndustrialEntity", "IOEntity"), ("DieselEngine", "StorageContainer"), ("VendingMachine", "ContainerIOEntity"),
    ("ContainerIOEntity", "IOEntity"), ("RFTimedExplosive", "TimedExplosive"), ("RFBroadcaster", "IOEntity"), ("RFReceiver", "IOEntity"),
    ("PlayerBoat", "BaseBoat"), ("BaseBoat", "BaseVehicle"), ("BaseVehicle", "BaseMountable"), ("HotAirBalloon", "BaseCombatEntity"),
    ("SteeringWheel", "BaseMountable"), ("ModularCar", "BaseModularVehicle"), ("BaseModularVehicle", "GroundVehicle"),
    ("GroundVehicle", "BaseVehicle"), ("BuildingPrivlidge", "StorageContainer"), ("HorseCorpse", "LootableCorpse"),
    ("LootableCorpse", "BaseCorpse"), ("BaseCorpse", "BaseCombatEntity"), ("ScientistNPC", "HumanNPC"), ("HumanNPC", "NPCPlayer"),
    ("NPCPlayer", "BasePlayer"), ("BasePlayer", "BaseCombatEntity"),
    // not a class of vanilla's: a ComputerStation with `isStatic`
    ("StaticComputerStation", "ComputerStation"),
];

fn chain(class: &str) -> Vec<String> {
    let base = |c: &&str| BASES.iter().find(|b| b.0 == *c).map(|b| b.1);
    std::iter::successors(Some(class), base).chain(["BaseEntity"]).map(String::from).collect()
}

/// A server that loaded one record per `(uid, prefab, class)`, `fill`ed by its index.
pub(super) fn loaded(types: &[(u64, u32, &str)], fill: impl Fn(usize, &mut ProtoEntity)) -> Harness {
    let (pos, g) = spawn_group();
    let ents: Vec<_> = types
        .iter()
        .enumerate()
        .map(|(i, &(id, prefab, _))| {
            let mut e = ent(id, prefab, g, pos);
            fill(i, &mut e);
            e
        })
        .collect();
    booted(types, &sav_bytes(&ents))
}

/// A server of the prefabs in `types` that loaded the save `sav`.
pub(super) fn booted(types: &[(u64, u32, &str)], sav: &[u8]) -> Harness {
    Harness::with_content(|_| {}, content(types, sav))
}

pub(super) fn content(types: &[(u64, u32, &str)], sav: &[u8]) -> Content {
    let mut truth = synthetic_truth();
    let info = |&(_, id, t): &(u64, u32, &str)| {
        let mut p = PrefabInfo { id, path: format!("assets/test/{t}.prefab"), type_name: t.into(), chain: chain(t), ..Default::default() };
        // what the class's own state is made from: without it our writers don't run
        let has = |c: &str| p.chain.iter().any(|x| x == c);
        let base = BaseFields {
            lock: has("BaseLock").then(Default::default),
            bag: has("SleepingBag").then(Default::default),
            diesel_engine: has("DieselEngine").then_some(60.0),
            ..Default::default()
        };
        p.fields.base = base;
        p.io = if has("StaticComputerStation") {
            Some(std::sync::Arc::new([("isStatic".to_owned(), true.into())].into_iter().collect()))
        } else {
            has("IndustrialCrafter").then(Default::default)
        };
        p
    };
    truth.prefabs = Prefabs::new(types.iter().map(info));
    Content { truth, save: Some(from_bytes(sav).unwrap()), ..Default::default() }
}

pub(super) fn find(h: &mut Harness, id: u64) -> Option<Entity> {
    let world = h.sim.world_mut();
    let mut q = world.query::<(Entity, &Networkable)>();
    q.iter(world).find(|(_, n)| n.id.0 == id).map(|(e, _)| e)
}

fn harness() -> Harness {
    let code = || Some(CODE.to_owned());
    loaded(&LOCKED, |i, e| match i {
        0 => e.modular_car = Some(Box::new(ModularCar { has_lock: true, lock_code: code(), whitelist_users: vec![FRIEND], ..Default::default() })),
        1 => e.steering_wheel = Some(Box::new(SteeringWheel { has_lock: true, lock_code: code() })),
        _ => e.player_boat = Some(Box::new(PlayerBoat { lock_code: code(), ..Default::default() })),
    })
}

/// Which locks' messages in `sent` hold `code`, having checked that each of `ids` was sent.
fn leaks(sent: &[ProtoEntity], ids: &[u64], code: &str, to: &str) -> Vec<String> {
    ids.iter()
        .filter(|&&id| {
            let msgs: Vec<_> = sent.iter().filter(|m| uid(m) == id).collect();
            assert!(!msgs.is_empty(), "{id} not sent: {to}");
            msgs.iter().any(|m| m.to_bytes().unwrap().windows(code.len()).any(|w| w == code.as_bytes()))
        })
        .map(|id| format!("{} {to}", LOCKED.iter().find(|l| l.0 == *id).unwrap().2))
        .collect()
}

/// The entity messages both players get once `ids` are dirty.
pub(super) fn updates(h: &mut Harness, ids: &[u64]) -> [Vec<ProtoEntity>; 2] {
    for &id in ids {
        if let Some(e) = find(h, id) {
            h.sim.world_mut().entity_mut(e).insert(NetworkDirty);
        }
    }
    let out = h.advance_updates();
    [1, 2].map(|conn| entities(&packets(&out, conn)))
}

#[test]
fn no_client_gets_a_lock_code() {
    let mut h = harness();
    let mut found = Vec::new();
    let ids = LOCKED.map(|l| l.0);
    let who = ["to a whitelisted player", "to a stranger"];
    for (conn, user) in [(1, FRIEND), (2, STRANGER)] {
        let sent: Vec<Packet> = packets(&h.join(conn, user), conn);
        found.extend(leaks(&entities(&sent), &ids, CODE, &format!("snapshot {}", who[conn as usize - 1])));
    }
    for (sent, who) in updates(&mut h, &ids).iter().zip(who) {
        found.extend(leaks(sent, &ids, CODE, &format!("update {who}")));
    }
    let car = find(&mut h, CAR).unwrap();
    assert!(try_set_new_code(h.sim.world_mut(), car, NEW_CODE, FRIEND));
    for (sent, who) in updates(&mut h, &[CAR]).iter().zip(who) {
        found.extend(leaks(sent, &[CAR], NEW_CODE, &format!("code set live, {who}")));
    }
    assert!(found.is_empty(), "lock code sent: {found:#?}");
}

/// PlayerBoatLock.Save: `hasLock` always, `lockCode` for the disk; the client's is what the pool left, `""` after a load.
#[test]
fn a_boat_lock_keeps_its_code_on_disk() {
    let mut h = harness();
    let e = find(&mut h, WHEEL).unwrap();
    let world = h.sim.world();
    let wheel = |info| *save(world, e, info).unwrap().steering_wheel.unwrap();
    let disk = SaveInfo::disk(1.0, 1);
    let form = |code: &str| SteeringWheel { has_lock: true, lock_code: Some(code.into()) };
    assert_eq!(wheel(SaveInfo { for_disk: false, ..disk }), form(""));
    assert_eq!(wheel(disk), form(CODE));
}

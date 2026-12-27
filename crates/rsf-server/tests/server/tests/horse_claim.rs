//! `ridablehorse.setforsale` and `RidableHorse.SERVER_Claim` as a client sends them.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, Packet, Payload};
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::{Vec3 as PVec3, v3};
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use super::metabolism_fixture::{give, rpc};
use crate::base::flags::{self, RESERVED2, RESERVED9, RESERVED10};
use crate::entity::Networkable;
use crate::entity::bounds::eyes_position;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::player_eyes::head_forward;
use crate::entity::player::{Player, flags as player_flags, model_flags};
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use crate::sim::heartbeat::Heartbeat;
use crate::vehicle::Mounted;
use crate::vehicle::horse_claim::SERVER_CLAIM;

const HORSE: u32 = 0x7600_0001;
const SEAT: u32 = 0x7600_0002;
pub(super) const HORSE_UPDATE: u32 = 0x7600_0003;
pub(super) const SINGLE: i32 = 760_001;
const DOUBLE: i32 = 760_002;
const BAG: i32 = 760_003;
const HORSE_PATH: &str = "assets/test/horse.prefab";

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["CLIENT_HorseUpdate"] = json!(HORSE_UPDATE);
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, chain: &[&str]| {
        let all = [chain, &["BaseMountable", "BaseCombatEntity", "BaseEntity"]].concat();
        list.push(json!({"prefabID": id, "path": path, "type": all[0], "typeChain": all, "fields": {"startHealth": 100.0}, "flags": 0}));
    };
    add(HORSE, HORSE_PATH, &["RidableHorse", "BaseVehicle"]);
    add(SEAT, "assets/test/horseseat.prefab", &["BaseVehicleSeat", "BaseVehicleMountPoint"]);
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let bounds = json!({"center": {"x": 0.0, "y": 1.0, "z": 0.0}, "extents": {"x": 0.5, "y": 1.0, "z": 0.5}});
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": HORSE, "path": HORSE_PATH, "bounds": bounds, "components": []}));
    files[2] = comps.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    for (itemid, slot) in [(SINGLE, "Saddle"), (DOUBLE, "SaddleDouble"), (BAG, "Basic")] {
        items.push(json!({"itemid": itemid, "shortname": format!("horse.test.{slot}"), "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Misc",
            "condition": {"enabled": false, "max": 0.0}, "components": [{"$type": "ItemModAnimalEquipment", "slot": slot}]}));
    }
    files[3] = Value::Array(items).to_string();
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: v3(0.0, 1.0, 0.0), size: PVec3 { x: 1.0, y: 2.0, z: 1.0 } };
    library.insert_prefab(HORSE, vec![Part { layer: 13, exclude_layers: 0, chain: Vec::new(), shape }]);
    let physics = crate::physics::Physics { library: std::sync::Arc::new(library), ..crate::physics::Physics::empty() };
    Content { truth: crate::truth::parse(&files).unwrap(), physics: Some(physics), ..Default::default() }
}

pub(super) struct Stable {
    pub h: Harness,
    me: Entity,
    pub horse: Entity,
    seats: [Entity; 3],
}

impl Stable {
    /// An admin looking at a wild horse 2 m ahead.
    fn new() -> Self {
        let mut h = Harness::with_content(|_| {}, content());
        h.join(1, 7);
        let me = player(&h, 1);
        let pos = h.sim.world().get::<crate::entity::Transform>(me).unwrap().position;
        h.wake(1, pos);
        let w = h.sim.world_mut();
        for mut c in w.query::<&mut crate::conn::Connection>().iter_mut(w) {
            c.auth_level = 1;
        }
        let mut p = w.get_mut::<Player>(me).unwrap();
        p.model_state.flags |= model_flags::ON_GROUND;
        p.flags |= player_flags::IS_ADMIN;
        let (eyes, fwd) = (eyes_position(w, me), head_forward(w, me));
        let at = Vec3::new(eyes.x + fwd.x * 2.0, pos.y, eyes.z + fwd.z * 2.0);
        let horse = spawn(w, HORSE, at, None);
        let seats = [(); 3].map(|()| spawn(w, SEAT, at, Some(horse)));
        flags::set_local(w, horse, RESERVED9, true);
        Self { h, me, horse, seats }
    }

    pub(super) fn for_sale() -> Self {
        let mut s = Self::new();
        s.h.send(1, ConsoleCommandC2S("ridablehorse.setforsale".into()).encode().unwrap());
        s
    }

    pub(super) fn claim(&mut self, token: i32) -> Vec<NetCommand> {
        let id = self.h.sim.world().get::<Networkable>(self.horse).unwrap().id.0;
        self.h.send(1, rpc(id, SERVER_CLAIM, token.to_le_bytes().to_vec()))
    }

    /// For sale, single saddle, double saddle.
    fn state(&self) -> [bool; 3] {
        [RESERVED2, RESERVED9, RESERVED10].map(|f| flags::has(self.h.sim.world(), self.horse, f))
    }

    fn seat(&self) -> Option<Entity> {
        self.h.sim.world().get::<Mounted>(self.me).map(|m| m.seat)
    }

    fn has(&self, uid: u64) -> bool {
        self.h.sim.world().get::<PlayerInventory>(self.me).unwrap().containers.item(uid).is_some()
    }
}

#[test]
fn setforsale_takes_the_saddle_off_the_horse_looked_at() {
    let mut s = Stable::new();
    assert_eq!(s.state(), [false, true, false]);
    s.h.send(1, ConsoleCommandC2S("ridablehorse.setforsale".into()).encode().unwrap());
    assert_eq!(s.state(), [true, false, false]);
}

#[test]
fn a_claim_with_a_saddle_buys_the_horse_and_mounts_the_buyer() {
    for (token, state, seat) in [(SINGLE, [false, true, false], 0), (DOUBLE, [false, false, true], 1)] {
        let mut s = Stable::for_sale();
        let (uid, _) = give(&mut s.h, 1, token, 1);
        s.claim(token);
        assert_eq!(s.state(), state);
        assert!(!s.has(uid), "the saddle is used");
        assert_eq!(s.seat(), Some(s.seats[seat]));
    }
}

/// `UseItem` → `ReduceItemOwnership` runs out of shares: `MarkDirty`, before `DoRemoves` marks it again.
#[test]
fn a_used_saddle_sends_its_container_at_once_and_at_the_heartbeat() {
    let mut s = Stable::for_sale();
    give(&mut s.h, 1, SINGLE, 1);
    s.h.advance(Duration::from_millis(1500));
    let now = s.h.now;
    s.h.sim.heartbeat = Heartbeat::first_at(now + Duration::from_millis(600));
    let mut sent = |out: Vec<NetCommand>| {
        packets(&out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER)).count()
    };
    let mut first = sent(s.claim(SINGLE));
    first += (0..4).map(|_| sent(s.h.advance(Duration::from_millis(100)))).sum::<usize>();
    let then: usize = (0..6).map(|_| sent(s.h.advance(Duration::from_millis(100)))).sum();
    assert_eq!((first, then), (1, 1));
}

#[test]
fn a_claim_is_refused_without_a_saddle_or_a_sale() {
    let mut s = Stable::for_sale();
    let (bag, _) = give(&mut s.h, 1, BAG, 1);
    s.claim(SINGLE);
    s.claim(BAG);
    assert_eq!((s.state(), s.seat(), s.has(bag)), ([true, false, false], None, true));

    let mut s = Stable::new();
    let (uid, _) = give(&mut s.h, 1, SINGLE, 1);
    s.claim(SINGLE);
    assert_eq!((s.state(), s.seat(), s.has(uid)), ([false, true, false], None, true));
}

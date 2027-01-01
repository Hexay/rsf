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
use crate::vehicle::horse_claim::{SERVER_CLAIM, SERVER_REQUEST_SADDLE_SWAP};

const HORSE: u32 = 0x7600_0001;
const SEAT: u32 = 0x7600_0002;
pub(super) const HORSE_UPDATE: u32 = 0x7600_0003;
pub(super) const START_LEADING: u32 = 0x7600_0005;
pub(super) const STOP_LEADING: u32 = 0x7600_0006;
pub(super) const SINGLE: i32 = 760_001;
pub(super) const DOUBLE: i32 = 760_002;
const BAG: i32 = 760_003;
const POST: u32 = 0x7600_0004;
const HORSE_PATH:&str = "assets/test/horse.prefab";

/// horse.saddlebag.
pub(super) const SADDLEBAG: i32 = 1_400_460_850;

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["client_horseupdate"] = json!(HORSE_UPDATE);
    pool["byName"]["client_startleading"] = json!(START_LEADING);
    pool["byName"]["client_stopleading"] = json!(STOP_LEADING);
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, chain: &[&str]| {
        let all = [chain, &["BaseMountable", "BaseCombatEntity", "BaseEntity"]].concat();
        let mut fields = json!({"startHealth": 100.0});
        if id == HORSE {
            fields["PurchaseOptions"] = json!([{"tokenItem": "item:horse.test.Saddle"}, {"tokenItem": "item:horse.test.SaddleDouble"}]);
            fields["maxMountDistance"] = json!(2.5);
            fields["pullingPlayerModifiers"] = json!([{"duration": 0.0, "source": "Interaction", "type": "MoveSpeed", "value": 0.0}]);
        }
        list.push(json!({"prefabID": id, "path": path, "type": all[0], "typeChain": all, "fields": fields, "flags": 0}));
    };
    add(HORSE, HORSE_PATH, &["RidableHorse", "BaseVehicle"]);
    add(POST, "assets/test/post.prefab", &[]);
    add(SEAT,"assets/test/horseseat.prefab", &["BaseVehicleSeat", "BaseVehicleMountPoint"]);
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let bounds = json!({"center": {"x": 0.0, "y": 1.0, "z": 0.0}, "extents": {"x": 0.5, "y": 1.0, "z": 0.5}});
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": HORSE, "path": HORSE_PATH, "bounds": bounds, "components": []}));
    files[2] = comps.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    for (itemid, slot, flag) in [(SINGLE, "Saddle", "Reserved9"), (DOUBLE, "SaddleDouble", "Reserved10"), (BAG, "Basic", "0")] {
        items.push(json!({"itemid": itemid, "shortname": format!("horse.test.{slot}"), "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Misc",
            "condition": {"enabled": false, "max": 0.0}, "components": [{"$type": "ItemModAnimalEquipment", "slot": slot, "WearableFlag": flag}]}));
    }
    items.push(json!({"itemid": SADDLEBAG, "shortname": "horse.saddlebag", "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Misc",
        "condition": {"enabled": false, "max": 0.0}, "components": [{"$type": "ItemModAnimalEquipment", "slot": "Basic", "additionalInventorySlots": 12}]}));
    files[3] = Value::Array(items).to_string();
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: v3(0.0, 1.0, 0.0), size: PVec3 { x: 1.0, y: 2.0, z: 1.0 } };
    library.insert_prefab(HORSE, vec![Part { layer: 13, exclude_layers: 0, chain: Vec::new(), shape }]);
    let post = PartShape::Box { center: v3(0.0, 1.0, 0.0), size: PVec3 { x: 0.2, y: 2.0, z: 0.2 } };
    library.insert_prefab(POST, vec![Part { layer: 21, exclude_layers: 0, chain: Vec::new(), shape: post }]);
    let physics = crate::physics::Physics { library: std::sync::Arc::new(library), ..crate::physics::Physics::empty() };
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.prefabs.field_poses = crate::truth::field_poses::FieldPoses::from_json(&clipping_pose().to_string()).unwrap().into();
    Content { truth, physics: Some(physics), ..Default::default() }
}

/// A lying capsule 1 m up, 0.4 m thick to each side.
fn clipping_pose() -> Value {
    let bits = |f: f32| format!("{:08x}", f.to_bits());
    let v = |x: f32, y: f32, z: f32| json!([bits(x), bits(y), bits(z)]);
    json!({"prefabs": [{"prefabID": HORSE, "fields": {"clippingMountCheckCollider": {
        "type": "CapsuleCollider", "collider": "CapsuleCollider", "path": "Body", "direction": 2, "center": v(0.0, 0.0, 0.0),
        "radius": bits(0.4), "height": bits(1.7), "localPosition": v(0.0, 1.0, 0.0), "lossyScale": v(1.0, 1.0, 1.0),
        "localRotation": [bits(0.0), bits(0.0), bits(0.0), bits(1.0)]
    }}}]})
}

pub(super) struct Stable {
    pub h: Harness,
    pub me: Entity,
    pub horse: Entity,
    seats: [Entity; 3],
}

impl Stable {
    /// An admin looking at a wild horse 2 m ahead.
    pub(super) fn new() -> Self {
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

    fn swap(&mut self, token: i32) -> Vec<NetCommand> {
        let id = self.h.sim.world().get::<Networkable>(self.horse).unwrap().id.0;
        self.h.send(1, rpc(id, SERVER_REQUEST_SADDLE_SWAP, token.to_le_bytes().to_vec()))
    }

    fn count(&self, itemid: i32) -> i32 {
        let inv = self.h.sim.world().get::<PlayerInventory>(self.me).unwrap();
        inv.containers.0.iter().flat_map(|c| &c.items).filter(|i| i.itemid == itemid).map(|i| i.amount).sum()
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

#[test]
fn a_saddle_swap_puts_the_other_saddle_on_and_gives_the_old_one_back() {
    let mut s = Stable::new();
    give(&mut s.h, 1, DOUBLE, 1);
    s.swap(BAG);
    s.swap(SINGLE);
    assert_eq!((s.state(), s.count(DOUBLE)), ([false, true, false], 1), "neither a bag nor a saddle we lack");
    s.swap(DOUBLE);
    assert_eq!((s.state(), s.count(DOUBLE), s.count(SINGLE)), ([false, false, true], 0, 1));
    s.swap(SINGLE);
    assert_eq!((s.state(), s.count(DOUBLE), s.count(SINGLE)), ([false, true, false], 1, 0));
}

#[test]
fn a_horse_for_sale_or_ridden_keeps_its_saddle() {
    let mut s = Stable::for_sale();
    give(&mut s.h, 1, DOUBLE, 1);
    s.swap(DOUBLE);
    assert_eq!((s.state(), s.count(DOUBLE)), ([true, false, false], 1));
    give(&mut s.h, 1, SINGLE, 1);
    s.claim(SINGLE);
    s.swap(DOUBLE);
    assert_eq!((s.state(), s.count(DOUBLE)), ([false, true, false], 1));
}

/// `RidableHorse.IsHorseClipping`: the claim still sells the horse.
#[test]
fn nobody_gets_on_a_horse_that_something_stands_in() {
    // the post's near side is 0.1 closer: inside 90 % of the capsule's 0.4, then between that and 0.4
    for (aside, seated) in [(0.45, false), (0.48, true)] {
        let mut s = Stable::for_sale();
        let w = s.h.sim.world_mut();
        let mut at = w.get::<crate::entity::Transform>(s.horse).unwrap().position;
        at.x += aside;
        spawn(w, POST, at, None);
        give(&mut s.h, 1, SINGLE, 1);
        s.claim(SINGLE);
        assert_eq!(s.state(), [false, true, false]);
        assert_eq!(s.seat().is_some(), seated, "{aside}");
    }
}

#[test]
fn a_restrained_player_only_gets_the_passenger_seat() {
    for (token, seat) in [(SINGLE, None), (DOUBLE, Some(2))] {
        let mut s = Stable::for_sale();
        s.h.sim.world_mut().get_mut::<Player>(s.me).unwrap().flags |= crate::entity::player_flags::pf::IS_RESTRAINED;
        give(&mut s.h, 1, token, 1);
        s.claim(token);
        assert_eq!(s.seat(), seat.map(|i: usize| s.seats[i]));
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
    let sent = |out: Vec<NetCommand>| {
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

//! A fish hung on a `FishMount`, swapped and taken off, through the client's RPCs.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player, truth_files};
use super::harness::packets;
use crate::base::flags::{self, RESERVED1};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::ItemDefinitions;

const MOUNT: u32 = 0x7601_0001;
const TROUT: i32 = 761_001;
const PERCH: i32 = 761_002;

fn content() -> Content {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let path = "assets/test/fishmount.prefab";
    prefabs.push(json!({"prefabID": MOUNT, "path": path, "type": "FishMount", "flags": 0,
        "typeChain": ["FishMount", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 1, "maxStackSize": 1}}));
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": MOUNT, "path": path, "components": [],
        "bounds": {"center": {"x": 0.0, "y": 0.6, "z": 0.0}, "extents": {"x": 0.4, "y": 0.6, "z": 0.4}}}));
    files[1] = Value::Array(prefabs).to_string();
    files[2] = comps.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    for (itemid, name, index) in [(TROUT, "trout", 2), (PERCH, "perch", 5)] {
        items.push(json!({"itemid": itemid, "shortname": format!("test.{name}"), "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Food",
            "condition": {"enabled": false, "max": 0.0}, "components": [{"$type": "ItemModFishable", "CanBeMounted": true, "FishMountIndex": index}]}));
    }
    files[3] = Value::Array(items).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

struct Room {
    f: Fight,
    e: Entity,
    id: u64,
}

impl Room {
    /// The player 1.5 m from a fish mount, its panel open.
    fn new() -> Self {
        let mut f = Fight::with(content());
        let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + 1.5);
        let w = f.h.sim.world_mut();
        let e = spawn(w, MOUNT, at, None);
        let id = id(w, e);
        let mut r = Self { f, e, id };
        r.rpc(id, RPC_OPEN_LOOT, Vec::new());
        r
    }

    /// What the caller got of the entity in the 0.2 s after an RPC.
    fn rpc(&mut self, entity: u64, name_id: u32, args: Vec<u8>) -> Vec<ProtoEntity> {
        let mut out = self.f.h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap());
        out.extend(self.f.h.advance(Duration::from_millis(200)));
        let id = self.id;
        let ours = |p: Packet| match p {
            Packet::Entities(m) if m.entity.base_networkable.as_deref().is_some_and(|n| n.uid.0 == id) => Some(m.entity.clone()),
            _ => None,
        };
        packets(&out, 1).into_iter().filter_map(ours).collect()
    }

    fn give(&mut self, itemid: i32) -> u64 {
        let p = player(&self.f.h, 1);
        let w = self.f.h.sim.world_mut();
        let item = crate::item_create::create(w, itemid, 1).unwrap();
        let uid = item.uid;
        w.resource_scope(|w, defs: Mut<ItemDefinitions>| {
            w.get_mut::<PlayerInventory>(p).unwrap().containers.give(&defs, item, Some(MAIN)).unwrap();
        });
        uid
    }

    fn move_item(&mut self, uid: u64, container: u64, slot: i8) -> Vec<ProtoEntity> {
        let me = id(self.f.h.sim.world(), player(&self.f.h, 1));
        let args = [&uid.to_le_bytes()[..], &container.to_le_bytes(), &[slot as u8], &1u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
        self.rpc(me, MOVE_ITEM, args)
    }

    fn container(&self) -> u64 {
        self.f.h.sim.world().get::<LootInventory>(self.e).unwrap().0.uid
    }

    fn has_fish(&self) -> bool {
        flags::has(self.f.h.sim.world(), self.e, RESERVED1)
    }
}

fn index(m: &ProtoEntity) -> i32 {
    m.simple_int.as_deref().unwrap().value
}

fn says_fish(m: &ProtoEntity) -> bool {
    m.base_entity.as_deref().unwrap().flags & RESERVED1 != 0
}

#[test]
fn a_hung_fish_shows_and_a_taken_one_is_gone() {
    let mut r = Room::new();
    let (fish, mount) = (r.give(TROUT), r.container());
    let hung = r.move_item(fish, mount, 0);
    let m = hung.last().expect("SendNetworkUpdate");
    assert_eq!((index(m), says_fish(m), r.has_fish()), (2, true, true));

    let taken = r.move_item(fish, 0, -1);
    let m = taken.last().expect("SendNetworkUpdate");
    assert_eq!((index(m), says_fish(m), r.has_fish()), (-1, false, false));
}

#[test]
fn a_fish_swapped_for_another_shows_the_new_one() {
    let mut r = Room::new();
    let (trout, perch, mount) = (r.give(TROUT), r.give(PERCH), r.container());
    r.move_item(trout, mount, 0);
    let swapped = r.move_item(perch, mount, 0);
    let m = swapped.last().expect("SendNetworkUpdate");
    assert_eq!((index(m), says_fish(m)), (5, true));
}

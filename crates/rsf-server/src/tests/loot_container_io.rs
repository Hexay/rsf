//! Looting entities that are no `StorageContainer` (`loot::container_io`).

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::PlayerUpdateLoot;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use super::harness::packets;
use crate::entity::Networkable;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::StringPool;

const WATER_BARREL: u32 = 3_746_060_889;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": WATER_BARREL, "path": "assets/prefabs/deployable/liquidbarrel/waterbarrel.prefab",
        "type": "LiquidContainer", "typeChain": ["LiquidContainer", "ContainerIOEntity", "IOEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"numSlots": 1, "maxStackSize": 20000, "allowedContents": "Liquid", "lootPanelName": "watercatcher",
            "onlyOneUser": false, "needsBuildingPrivilegeToUse": false, "startingAmount": 0}}));
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": WATER_BARREL, "components": [],
        "bounds": {"center": {"x": 0.0, "y": 0.6, "z": 0.0}, "extents": {"x": 0.4, "y": 0.6, "z": 0.4}}}));
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn named<'a>(ps: &'a [Packet], pool: &StringPool, name: &str) -> Vec<&'a RpcMessage> {
    let id = pool.get(name);
    ps.iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == id => Some(&**r),
            _ => None,
        })
        .collect()
}

#[test]
fn a_water_barrel_opens_its_one_liquid_slot() {
    let mut f = Fight::with(content());
    let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + 1.5);
    let w = f.h.sim.world_mut();
    for (name, id) in [("RPC_OpenLootPanel", 0x7100_0101), ("UpdateLoot", 0x7100_0102)] {
        w.resource_mut::<StringPool>().insert(name, id);
    }
    let e = crate::entity::spawn::spawn_prefab(w, WATER_BARREL, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    let id = w.get::<Networkable>(e).unwrap().id.0;

    let m = RpcMessage { entity: id, name_id: RPC_OPEN_LOOT, args: Vec::new() };
    let mut out = f.h.send(1, m.encode().unwrap());
    out.extend(f.h.advance(Duration::from_millis(200)));
    let ps = packets(&out, 1);
    let pool = f.h.sim.world().resource::<StringPool>().clone();
    let panel = named(&ps, &pool, "RPC_OpenLootPanel");
    assert_eq!(panel[0].args[4..], *b"watercatcher");
    let loot = named(&ps, &pool, "UpdateLoot");
    let loot = PlayerUpdateLoot::decode(&loot.last().expect("UpdateLoot").args, rsf_proto::Limits::NONE).unwrap();
    let c = &loot.containers[0];
    assert_eq!((c.slots, c.max_stack_size, c.allowed_contents), (1, 20000, 2));
    assert!(c.contents.is_empty(), "{:?}", c.contents);
    assert!(crate::base::flags::has(f.h.sim.world(), e, crate::base::flags::OPEN), "open while looted");
}

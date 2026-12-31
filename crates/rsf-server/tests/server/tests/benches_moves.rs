//! What moving items into and out of the benches sends and where the items end up.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::{BaseEntity, Entity as ProtoEntity};
use serde_json::{Value, json};

use super::benches::{CHARCOAL, COOKING, ICE_SPEAR, MIXING, POWDER, REPAIR, SPEAR, SULFUR};
use super::blueprints::{Extra, Lab, content};
use super::craft_fixture::HATCHET;
use super::harness::{Harness, packets};
use crate::base::flags::ON;
use crate::children::templates::{Attach, ChildDef, ChildTemplates};
use crate::deployable::signs::access::{owner, set_owner};
use crate::entity::save::{SaveInfo, save};

const CUPBOARD: u32 = 0x7200_0011;
const TROPHY: u32 = 0x7200_0012;

/// `UpdateLoot`s the player gets in the next `secs`.
fn panels(l: &mut Lab, secs: f32) -> usize {
    let name = crate::deployable::ctx::pooled(l.c.h.sim.world(), "UpdateLoot");
    let mut n = 0;
    for _ in 0..(secs / 0.05).round() as usize {
        let out = l.c.h.advance(std::time::Duration::from_millis(50));
        n += packets(&out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == name)).count();
    }
    n
}

fn storage(id: u32, class: &str, fields: Value) -> Value {
    json!({"prefabID": id, "path": format!("assets/test/{class}.prefab"), "type": class,
        "typeChain": [class, "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": fields})
}

#[test]
fn a_quick_move_onto_a_taken_repair_bench_swaps() {
    let mut l = Lab::new();
    let e = l.open(REPAIR);
    l.lay(e, SPEAR, 0, 1);
    l.lay(e, ICE_SPEAR, -1, 1);
    assert_eq!(l.slot(e, 0).map(|s| s.0), Some(ICE_SPEAR));
    assert_eq!((l.has(SPEAR), l.has(ICE_SPEAR)), (1, 0));
}

#[test]
fn a_cupboard_takes_tools_from_slot_24_and_a_trophy_swaps_its_first() {
    let extra = Extra {
        prefabs: vec![
            storage(CUPBOARD, "BuildingPrivlidge", json!({"startHealth": 200.0, "inventorySlots": 29, "allowedConstructionItems": ["item:hatchet"]})),
            storage(TROPHY, "HuntingTrophy", json!({"startHealth": 200.0, "inventorySlots": 100, "maxStackSize": 1})),
        ],
        ..Default::default()
    };
    let mut l = Lab::joined(Harness::with_content(|c| c.blueprints.db = Some(None), content(&extra)));
    let quick = |l: &mut Lab, e: Entity, itemid: i32| {
        l.c.give(itemid, 1, 0);
        let (uid, player) = (l.uid(itemid), l.player);
        crate::loot::deposit::move_to_loot(l.c.h.sim.world_mut(), player, e, 0, uid, -1, 1);
    };
    let e = l.spawn(CUPBOARD, 1.5);
    for itemid in [HATCHET, SPEAR, HATCHET] {
        quick(&mut l, e, itemid);
    }
    assert_eq!([24, 0, 25].map(|s| l.slot(e, s).map(|i| i.0)), [Some(HATCHET), Some(SPEAR), Some(HATCHET)]);
    let e = l.spawn(TROPHY, 1.5);
    quick(&mut l, e, SPEAR);
    quick(&mut l, e, ICE_SPEAR);
    assert_eq!([0, 1].map(|s| l.slot(e, s).map(|i| i.0)), [Some(ICE_SPEAR), None]);
}

#[test]
fn a_storage_containers_stack_limit_holds_and_its_panel_names_it() {
    let (mut l, e) = sorting("StorageContainer", json!({"startHealth": 200.0, "inventorySlots": 1, "maxStackSize": 5, "isLootable": true}));
    l.lay(e, CHARCOAL, 0, 12);
    assert_eq!((l.slot(e, 0).map(|s| s.1), l.has(CHARCOAL)), (Some(5), 7));
    let c = &l.c.h.sim.world().get::<crate::loot::LootInventory>(e).unwrap().0;
    assert_eq!(crate::item::save::save_container_with(c, true).max_stack_size, 5);
}

#[test]
fn excess_given_back_sends_no_panel() {
    let mut l = Lab::new();
    let t = l.open(MIXING);
    l.lay(t, CHARCOAL, 0, 37);
    l.lay(t, SULFUR, 1, 20);
    panels(&mut l, 0.5);
    l.switch(t, true);
    assert!(l.on(t, ON));
    assert_eq!((l.slot(t, 0).map(|s| s.1), l.has(CHARCOAL)), (Some(30), 7));
    assert_eq!(panels(&mut l, 0.5), 0);
}

#[test]
fn a_refill_sends_a_panel_only_to_an_open_table() {
    let mut l = Lab::new();
    l.open(REPAIR);
    panels(&mut l, 0.5);
    let t = l.spawn(MIXING, 1.5);
    l.c.give(CHARCOAL, 90, 0);
    l.c.give(SULFUR, 60, 0);
    l.fill(t, 0, 1);
    assert_eq!(panels(&mut l, 0.5), 0, "an empty table");
    l.switch(t, true);
    l.c.run(1.5);
    assert_eq!(l.slot(t, 0).map(|s| s.0), Some(POWDER));
    l.fill(t, 0, 1);
    assert_eq!((l.slot(t, 0).map(|s| s.0), l.has(POWDER)), (Some(CHARCOAL), 10));
    assert_eq!(panels(&mut l, 0.5), 0, "the product given back");
    l.send(t, crate::loot::panel::RPC_OPEN_LOOT, Vec::new());
    panels(&mut l, 0.5);
    l.fill(t, 0, 1);
    assert_eq!(panels(&mut l, 0.5), 1, "open");
}

#[test]
fn a_container_allows_what_its_prefab_says() {
    let mut l = Lab::new();
    let allowed = [MIXING, COOKING, REPAIR].map(|prefab| {
        let e = l.spawn(prefab, 1.5);
        let saved = save(l.c.h.sim.world(), e, SaveInfo::disk(0.0, 0)).unwrap();
        saved.storage_box.unwrap().contents.unwrap().allowed_contents
    });
    assert_eq!(allowed, [-1, -1, 1]);
}

const HAT: i32 = 0x7300_0001;
const PACK: i32 = 0x7300_0002;
const CARBURETOR: i32 = 0x7300_0003;

/// `prefab` spawned with attire and an engine part to quick-move into it.
fn sorting(class: &str, fields: Value) -> (Lab, Entity) {
    let item = |id: i32, category: &str, flags: &str, component: Value| {
        json!({"itemid": id, "shortname": format!("test.{id}"), "stackable": 1, "category": category, "flags": flags, "itemType": "Generic",
            "condition": {"enabled": false, "max": 0.0}, "components": [component]})
    };
    let extra = Extra {
        prefabs: vec![storage(CUPBOARD, class, fields)],
        items: vec![
            item(HAT, "Attire", "0", json!({"$type": "ItemModWearable"})),
            item(PACK, "Attire", "Backpack", json!({"$type": "ItemModWearable"})),
            item(CARBURETOR, "Component", "0", json!({"$type": "ItemModEngineItem", "engineItemType": "Carburetor", "tier": 1})),
        ],
        ..Default::default()
    };
    let mut l = Lab::joined(Harness::with_content(|c| c.blueprints.db = Some(None), content(&extra)));
    let e = l.open(CUPBOARD);
    (l, e)
}

#[test]
fn a_locker_sorts_attire_and_belt_items_and_refuses_when_full() {
    let (mut l, e) = sorting("Locker", json!({"startHealth": 200.0, "inventorySlots": 14, "maxStackSize": 1}));
    for itemid in [SPEAR, HAT, PACK] {
        l.lay(e, itemid, -1, 1);
    }
    assert_eq!([8, 0, 7].map(|s| l.slot(e, s).map(|i| i.0)), [Some(SPEAR), Some(HAT), Some(PACK)]);
    l.lay(e, SPEAR, 1, 1);
    assert_eq!((l.slot(e, 1).map(|i| i.0), l.has(SPEAR)), (None, 1), "no weapon in a clothing slot");
    for _ in 0..5 {
        l.lay(e, ICE_SPEAR, -1, 1);
    }
    assert_eq!(l.has(ICE_SPEAR), 0);
    l.lay(e, ICE_SPEAR, -1, 1);
    assert_eq!((l.slot(e, 1).map(|i| i.0), l.has(ICE_SPEAR)), (None, 1), "the belt row is full");
}

#[test]
fn an_engine_takes_a_part_only_in_its_types_slot() {
    let slots = json!(["Crankshaft", "Carburetor", "SparkPlug", "Carburetor"]);
    let (mut l, e) = sorting("EngineStorage", json!({"startHealth": 200.0, "inventorySlots": 4, "maxStackSize": 1, "slotTypes": slots}));
    for itemid in [SPEAR, CARBURETOR, CARBURETOR, CARBURETOR] {
        l.c.give(itemid, 1, 0);
        let (uid, player) = (l.uid(itemid), l.player);
        crate::loot::deposit::move_to_loot(l.c.h.sim.world_mut(), player, e, 0, uid, -1, 1);
    }
    assert_eq!([0, 1, 2, 3].map(|s| l.slot(e, s).map(|i| i.0)), [None, Some(CARBURETOR), None, Some(CARBURETOR)]);
    assert_eq!((l.has(SPEAR), l.has(CARBURETOR)), (1, 1));
}

#[test]
fn the_cooking_benchs_oven_has_the_benchs_owner() {
    let mut l = Lab::new();
    let e = l.spawn(COOKING, 1.5);
    let oven = ChildDef {
        prefab: REPAIR,
        attach: Attach::Parent { index: 0, bone: 0 },
        pos: rsf_physics::v3(-0.593, 0.0, 0.0),
        rot: rsf_physics::quat(0.0, 0.0, 0.0, 1.0),
        special_group: None,
        saved: true,
        dies_with_root: true,
        marker: false,
        skip: false,
        embedded: false,
        nested_at: None,
        reparent: None,
        keeper: None,
        disk: ProtoEntity { base_entity: Some(Box::new(BaseEntity::default())), ..Default::default() },
    };
    let w = l.c.h.sim.world_mut();
    w.insert_resource(ChildTemplates(HashMap::from([(COOKING, Arc::new(vec![oven]))])));
    set_owner(w, e, 76_561_190_000_000_000);
    crate::children::spawn_for(w, e);
    let oven = crate::children::children_of(w, e)[0];
    assert_eq!(owner(w, oven), 76_561_190_000_000_000);
}

//! Learning blueprints: studying an item, the research table, the tech tree and experiments, and
//! what the owner's `persistantData` and `craft.add` make of it.

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use serde_json::json;

use super::craft_fixture::*;
use super::harness::*;
use crate::deployable::ctx::Rpc;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::{NetId, NetIndex};
use crate::item::Item;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use crate::testing::synthetic_truth_files;
use crate::truth::blueprints::Blueprints;
use crate::truth::scriptables::Scriptables;

const BP_BASE: i32 = -996_920_608;
const SCRAP: i32 = -932_201_673;
const BOLT: i32 = 1_588_298_435;
const RESEARCH: u32 = 146_554_961;
const BENCH: u32 = 2_561_955_800;

fn node(id: i32, item: Option<&str>, group: &str, inputs: &[i32], outputs: &[i32]) -> serde_json::Value {
    json!({"id": id, "itemDef": item.map(|i| format!("item:{i}")), "groupName": group, "inputs": inputs, "outputs": outputs, "costOverride": -1})
}

fn content() -> Content {
    let mut files = synthetic_truth_files();
    let item = |id: i32, name: &str, stack: i32, rarity: &str| {
        json!({"itemid": id, "shortname": name, "stackable": stack, "category": "Misc", "flags": "0", "itemType": "Generic", "rarity": rarity,
            "condition": {"enabled": false, "max": 0.0}, "components": []})
    };
    let mut items: Vec<serde_json::Value> = serde_json::from_str(&files[3]).unwrap();
    items.extend([
        item(BP_BASE, "blueprintbase", 1000, "None"),
        item(SCRAP, "scrap", 1000, "None"),
        item(HATCHET, "hatchet", 1, "Common"),
        item(PICKAXE, "pickaxe", 1, "Uncommon"),
        item(BOLT, "rifle.bolt", 1, "Rare"),
    ]);
    files[3] = serde_json::Value::Array(items).to_string();
    let mut e: Vec<serde_json::Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, class: &str, fields: serde_json::Value| {
        let chain = [class, "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
        e.push(json!({"prefabID": id, "path": path, "type": class, "typeChain": chain, "fields": fields}));
    };
    add(RESEARCH, "assets/prefabs/deployable/research table/researchtable_deployed.prefab", "ResearchTable", json!({"startHealth": 200.0, "inventorySlots": 2}));
    add(
        BENCH,
        "assets/prefabs/deployable/tier 1 workbench/workbench1.deployed.prefab",
        "Workbench",
        json!({"startHealth": 500.0, "inventorySlots": 12, "techTrees": ["TechTreeData:T0"]}),
    );
    files[1] = serde_json::Value::Array(e).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    let bp = |id: i32, rarity: &str| {
        json!({"$itemid": id, "ingredients": [{"itemDef": "item:wood", "amount": 10.0}], "userCraftable": true, "isResearchable": true,
            "rarity": rarity, "time": 1.0, "amountToCreate": 1, "defaultBlueprint": false})
    };
    let bps = json!({"blueprints": [bp(HATCHET, "Common"), bp(PICKAXE, "Uncommon"), bp(BOLT, "Rare")], "defaultBlueprints": []});
    truth.blueprints = Blueprints::from_json(&bps.to_string(), &truth.items).unwrap();
    let tree = json!({"TechTreeData:T0": {"techTreeLevel": 0, "AllowedEras": ["None"], "RequireGameMode": false, "nodes": [
        node(1, None, "Entry", &[], &[2]), node(2, Some("hatchet"), "", &[1], &[3]),
        node(3, Some("pickaxe"), "", &[2], &[4]), node(4, Some("rifle.bolt"), "", &[3], &[])]}});
    truth.prefabs.scriptables = Scriptables::from_json(&tree.to_string()).unwrap().into();
    Content { truth, ..Default::default() }
}

struct Lab {
    c: Crafter,
    player: Entity,
}

impl Lab {
    fn new() -> Self {
        Self::over(None)
    }

    /// On the blueprint file `db`.
    fn over(db: Option<std::path::PathBuf>) -> Self {
        let mut h = Harness::with_content(|c| c.blueprints.db = Some(db), content());
        h.join(1, 7);
        let player = h.sim.world().resource::<NetIndex>().0[&NetId(A_ID)];
        let pos = h.sim.world().get::<crate::entity::Transform>(player).unwrap().position;
        h.wake(1, pos);
        h.advance(std::time::Duration::from_millis(1100));
        Lab { c: Crafter { h, pos }, player }
    }

    fn spawn(&mut self, prefab: u32) -> Entity {
        let w = self.c.h.sim.world_mut();
        let e = crate::entity::spawn::spawn_prefab(w, prefab, self.c.pos, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, e);
        e
    }

    fn call(&mut self, target: Entity, key: &'static str, args: &[u8]) {
        let run = crate::deployable::farm::handler(key).unwrap();
        run(self.c.h.sim.world_mut(), &Rpc { player: self.player, target, key, args }).unwrap();
    }

    fn put(&mut self, into: Entity, itemid: i32, amount: i32, slot: i32) {
        let w = self.c.h.sim.world_mut();
        let mut item: Item = crate::item_create::create(w, itemid, amount).unwrap();
        item.position = slot;
        w.get_mut::<LootInventory>(into).unwrap().0.insert(item).unwrap();
    }

    fn slot(&self, e: Entity, slot: i32) -> Option<(i32, i32, i32)> {
        let inv = &self.c.h.sim.world().get::<LootInventory>(e).unwrap().0;
        inv.slot(slot).map(|i| &inv.items[i]).map(|i| (i.itemid, i.amount, crate::item::bp_target(i)))
    }

    /// The owner's `unlockedItems` in the last own-entity update of `out`.
    fn sent(out: &[NetCommand]) -> Option<Vec<i32>> {
        packets(out, 1).into_iter().rev().find_map(|p| match p {
            Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == A_ID) => {
                Some(e.entity.base_player?.persistant_data?.unlocked_items)
            }
            _ => None,
        })
    }

    fn can_craft(&mut self, itemid: i32) -> bool {
        let out = self.c.console(&add_exact(itemid, 1));
        !replies(&out).iter().any(|r| r.contains("can't craft"))
    }
}

/// The bodies of the `UnlockedBlueprint` RPCs in `out`.
fn unlocked_rpcs(l: &Lab, out: &[NetCommand]) -> Vec<Vec<u8>> {
    let name = crate::deployable::ctx::pooled(l.c.h.sim.world(), "UnlockedBlueprint");
    let of = |p| match p {
        Packet::RpcMessage(r) if r.name_id == name => Some(r.args),
        _ => None,
    };
    packets(out, 1).into_iter().filter_map(of).collect()
}

#[test]
fn what_was_learned_survives_a_restart_in_the_file() {
    let file = std::env::temp_dir().join(format!("rsf-blueprints-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let mut l = Lab::over(Some(file.clone()));
    let player = l.player;
    crate::blueprints::player::unlock(l.c.h.sim.world_mut(), player, PICKAXE);
    let out = l.c.h.advance(NET);
    assert_eq!(Lab::sent(&out), Some(vec![PICKAXE]));
    assert_eq!(unlocked_rpcs(&l, &out), [PICKAXE.to_le_bytes()]);
    drop(l);
    let mut l = Lab::over(Some(file.clone()));
    l.c.give(WOOD, 100, 0);
    assert!(l.can_craft(PICKAXE));
    assert!(!l.can_craft(BOLT));
    let player = l.player;
    crate::blueprints::player::reset(l.c.h.sim.world_mut(), player);
    assert!(!l.can_craft(PICKAXE));
    drop(l);
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn unlockall_takes_every_craftable_blueprint_in_list_order() {
    let mut l = Lab::new();
    let player = l.player;
    crate::blueprints::player::unlock_all(l.c.h.sim.world_mut(), player);
    let out = l.c.h.advance(NET);
    assert_eq!(Lab::sent(&out), Some(vec![HATCHET, PICKAXE, BOLT]));
    assert_eq!(unlocked_rpcs(&l, &out), [0i32.to_le_bytes()]);
}

#[test]
fn a_studied_blueprint_is_kept_and_craftable() {
    let mut l = Lab::new();
    l.c.give(WOOD, 100, 0);
    assert!(!l.can_craft(PICKAXE));
    l.c.give(BP_BASE, 2, 0);
    let w = l.c.h.sim.world_mut();
    let mut inv = w.get_mut::<PlayerInventory>(l.player).unwrap();
    let item = inv.containers.0[0].items.iter_mut().find(|i| i.itemid == BP_BASE).unwrap();
    item.instance_data.get_or_insert_with(Default::default).blueprint_target = PICKAXE;
    let uid = item.uid;
    let study = |l: &mut Lab| {
        let mut args = uid.to_le_bytes().to_vec();
        args.extend(5u32.to_le_bytes());
        args.extend(b"study");
        l.c.h.send(1, super::inventory::rpc(ITEM_CMD, args))
    };
    let out = study(&mut l);
    assert_eq!(Lab::sent(&out), Some(vec![PICKAXE]));
    assert_eq!(l.c.amount(BP_BASE), 1, "one of the two is used");
    study(&mut l);
    assert_eq!(l.c.amount(BP_BASE), 1, "already unlocked: kept");
    assert!(l.can_craft(PICKAXE));
}

#[test]
fn research_costs_scrap_and_leaves_a_blueprint() {
    let mut l = Lab::new();
    let t = l.spawn(RESEARCH);
    l.put(t, PICKAXE, 1, 0);
    l.put(t, SCRAP, 50, 1);
    l.call(t, "ResearchTable.DoResearch", &[]);
    l.c.run(9.0);
    assert_eq!(l.slot(t, 0), Some((PICKAXE, 1, 0)));
    l.c.run(1.2);
    assert_eq!(l.slot(t, 0), Some((BP_BASE, 1, PICKAXE)));
    assert_eq!(l.slot(t, 1), Some((SCRAP, 20, 0)));
}

#[test]
fn research_short_of_scrap_changes_nothing() {
    let mut l = Lab::new();
    let t = l.spawn(RESEARCH);
    l.put(t, PICKAXE, 1, 0);
    l.put(t, SCRAP, 29, 1);
    l.call(t, "ResearchTable.DoResearch", &[]);
    l.c.run(10.2);
    assert_eq!((l.slot(t, 0), l.slot(t, 1)), (Some((PICKAXE, 1, 0)), Some((SCRAP, 29, 0))));
}

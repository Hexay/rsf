//! Learned blueprints: the file, `unlockall`, studying one's own item, and what the owner's
//! `persistantData` and `craft.add` make of it. Learning at a bench: `blueprints_bench`.

use bevy_ecs::prelude::*;
use rsf_net::{Packet, Payload, RpcMessage};
use serde_json::json;

use super::craft_fixture::*;
use super::harness::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use crate::testing::synthetic_truth_files;
use crate::truth::StringPool;
use crate::truth::blueprints::Blueprints;
use crate::truth::scriptables::Scriptables;

pub(super) const BP_BASE: i32 = -996_920_608;
pub(super) const SCRAP: i32 = -932_201_673;
pub(super) const BOLT: i32 = 1_588_298_435;
pub(super) const RESEARCH: u32 = 146_554_961;
pub(super) const BENCH: u32 = 2_561_955_800;
/// The spear's.
pub(super) const RECYCLE_STAT: &str = "recycled_spears";

fn node(id: i32, item: Option<&str>, group: &str, inputs: &[i32], outputs: &[i32]) -> serde_json::Value {
    json!({"id": id, "itemDef": item.map(|i| format!("item:{i}")), "groupName": group, "inputs": inputs, "outputs": outputs, "costOverride": -1})
}

/// What a test puts on top of the synthetic truth: items, prefabs (entities.json records), scriptables,
/// items with a blueprint.
#[derive(Default)]
pub(super) struct Extra {
    pub(super) prefabs: Vec<serde_json::Value>,
    pub(super) items: Vec<serde_json::Value>,
    pub(super) scriptables: serde_json::Map<String, serde_json::Value>,
    pub(super) learnable: Vec<i32>,
}

pub(super) fn content(extra: &Extra) -> Content {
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
    items.extend(super::benches::items());
    items.extend(extra.items.iter().cloned());
    files[3] = serde_json::Value::Array(items).to_string();
    let mut e: Vec<serde_json::Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, class: &str, fields: serde_json::Value| {
        let own = if class == "CookingWorkbench" { "MixingTable" } else { class };
        let chain = [class, own, "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
        e.push(json!({"prefabID": id, "path": path, "type": class, "typeChain": chain, "fields": fields}));
    };
    add(RESEARCH, "assets/prefabs/deployable/research table/researchtable_deployed.prefab", "ResearchTable", json!({"startHealth": 200.0, "inventorySlots": 2}));
    add(
        BENCH,
        "assets/prefabs/deployable/tier 1 workbench/workbench1.deployed.prefab",
        "Workbench",
        json!({"startHealth": 500.0, "inventorySlots": 12, "upgradeSlotCount": 10, "Workbenchlevel": 1, "techTrees": ["TechTreeData:Hard", "TechTreeData:T0"],
            "cachedUpgradeVisualPoints": super::benches_upgrades::visual_points()}),
    );
    for (id, path, class, fields) in super::benches::prefabs() {
        add(id, path, class, fields);
    }
    e.extend(extra.prefabs.iter().cloned());
    files[1] = serde_json::Value::Array(e).to_string();
    let mut comps: serde_json::Value = serde_json::from_str(&files[2]).unwrap();
    let added = extra.prefabs.iter().map(|p| u32::try_from(p["prefabID"].as_u64().unwrap()).unwrap());
    for id in [RESEARCH, BENCH].into_iter().chain(super::benches::prefabs().map(|p| p.0)).chain(added) {
        let components = if id == BENCH { super::benches_upgrades::comfort_trigger() } else { json!([]) };
        comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": id, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": components,
            "bounds": {"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 1.0, "y": 0.5, "z": 0.5}}}));
    }
    files[2] = comps.to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    let bp = |id: i32, rarity: &str| {
        json!({"$itemid": id, "ingredients": [{"itemDef": "item:wood", "amount": 10.0}], "userCraftable": true, "isResearchable": true,
            "rarity": rarity, "time": 1.0, "amountToCreate": 1, "defaultBlueprint": false})
    };
    // not in the items' order, as blueprints.json isn't
    let mut known = vec![bp(super::benches::SPEAR, "Common"), bp(BOLT, "Rare"), bp(HATCHET, "Common"), bp(PICKAXE, "Uncommon")];
    known[0]["scrapFromRecycle"] = json!(5);
    known[0]["RecycleStat"] = json!(RECYCLE_STAT);
    known.extend(extra.learnable.iter().map(|&id| bp(id, "Common")));
    let bps = json!({"blueprints": known, "defaultBlueprints": []});
    truth.blueprints = Blueprints::from_json(&bps.to_string(), &truth.items).unwrap();
    // node 7: by way of the pickaxe (30) or of the hatchet (15)
    let mut tree = json!({"TechTreeData:T0": {"techTreeLevel": 0, "AllowedEras": ["None"], "RequireGameMode": false, "nodes": [
        node(1, None, "Entry", &[], &[2]), node(2, Some("hatchet"), "", &[1], &[3]),
        node(3, Some("pickaxe"), "", &[2], &[4]), node(4, Some("rifle.bolt"), "", &[3], &[]),
        node(5, Some("pickaxe"), "", &[1], &[7]), node(6, Some("hatchet"), "", &[1], &[7]),
        node(7, Some("rifle.bolt"), "", &[5, 6], &[])]},
        "TechTreeData:Hard": {"techTreeLevel": 0, "AllowedEras": ["None"], "RequireGameMode": true, "nodes": []}});
    tree.as_object_mut().unwrap().extend(super::benches::recipes());
    tree.as_object_mut().unwrap().extend(extra.scriptables.clone());
    truth.prefabs.scriptables = Scriptables::from_json(&tree.to_string()).unwrap().into();
    let bench = truth.prefabs.id_of("assets/prefabs/deployable/tier 1 workbench/workbench1.deployed.prefab").unwrap();
    let experimental = ["wood", "hatchet", "pickaxe"].map(String::from).to_vec();
    truth.loot.0.insert(bench, crate::truth::loot::LootTable { experimental, ..Default::default() });
    Content { truth, ..Default::default() }
}

pub(super) struct Lab {
    pub(super) c: Crafter,
    pub(super) player: Entity,
}

impl Lab {
    pub(super) fn new() -> Self {
        Self::over(None)
    }

    /// On the blueprint file `db`.
    pub(super) fn over(db: Option<std::path::PathBuf>) -> Self {
        Self::with(|c| c.blueprints.db = Some(db))
    }

    pub(super) fn with(f: impl FnOnce(&mut crate::config::ServerConfig)) -> Self {
        Self::joined(Harness::with_content(f, content(&Extra::default())))
    }

    /// On a server whose first player joins now.
    pub(super) fn joined(mut h: Harness) -> Self {
        let mut pool = h.sim.world_mut().resource_mut::<StringPool>();
        for (name, id) in [("UnlockedBlueprint", 0x7100_0101), ("RPC_OpenLootPanel", 0x7100_0102), ("UpdateLoot", 0x7100_0103)] {
            pool.insert(name, id);
        }
        h.join(1, 7);
        let player = h.sim.world().resource::<NetIndex>().0[&NetId(A_ID)];
        let pos = h.sim.world().get::<crate::entity::Transform>(player).unwrap().position;
        h.wake(1, pos);
        h.advance(std::time::Duration::from_millis(1100));
        Lab { c: Crafter { h, pos }, player }
    }

    /// `prefab`, `ahead` metres in front of the player.
    pub(super) fn spawn(&mut self, prefab: u32, ahead: f32) -> Entity {
        self.spawn_at(prefab, 0.0, ahead)
    }

    pub(super) fn spawn_at(&mut self, prefab: u32, right: f32, ahead: f32) -> Entity {
        let at = Vec3::new(self.c.pos.x + right, self.c.pos.y, self.c.pos.z + ahead);
        let w = self.c.h.sim.world_mut();
        let e = crate::entity::spawn::spawn_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, e);
        e
    }

    /// The client's RPC `key` (`Class.Method`) on `target`, guards and all.
    pub(super) fn call(&mut self, target: Entity, key: &str, args: Vec<u8>) -> Vec<NetCommand> {
        let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
        self.send(target, name_id, args)
    }

    pub(super) fn send(&mut self, target: Entity, name_id: u32, args: Vec<u8>) -> Vec<NetCommand> {
        let entity = self.c.h.sim.world().get::<Networkable>(target).unwrap().id.0;
        self.c.h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap())
    }

    /// The client's `ItemCmd` "study" on item `uid`.
    pub(super) fn study(&mut self, uid: u64) -> Vec<NetCommand> {
        let args = [&uid.to_le_bytes()[..], &5u32.to_le_bytes(), b"study"].concat();
        self.send(self.player, ITEM_CMD, args)
    }

    pub(super) fn slot(&self, e: Entity, slot: i32) -> Option<(i32, i32, i32)> {
        let inv = &self.c.h.sim.world().get::<LootInventory>(e).unwrap().0;
        inv.slot(slot).map(|i| &inv.items[i]).map(|i| (i.itemid, i.amount, crate::item::bp_target(i)))
    }

    /// The owner's `unlockedItems` in the last own-entity update of `out`.
    pub(super) fn sent(out: &[NetCommand]) -> Option<Vec<i32>> {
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
pub(super) fn unlocked_rpcs(l: &Lab, out: &[NetCommand]) -> Vec<Vec<u8>> {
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

/// The values are a vanilla server's own `player.blueprints.18.db`.
#[test]
fn the_file_has_vanillas_journal_table_and_column_types() {
    use rsf_proto::generated::protobuf::PersistantPlayer;
    use rsf_proto::{Limits, Message};
    let file = std::env::temp_dir().join(format!("rsf-blueprints-file-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let info = [0x18, 0xB0, 0x99, 0x97, 0xD6, 0xF8, 0xFF, 0xFF, 0xFF, 0xFF, 0x01, 0x18, 0x9A, 0x91, 0x96, 0xBE, 0x03];
    let db = crate::blueprints::db::Db::open(&file).unwrap();
    db.set(76_561_190_000_000_000, &PersistantPlayer::decode(&info, Limits::NONE).unwrap(), 1_798_231_012).unwrap();
    drop(db);
    let c = rusqlite::Connection::open(&file).unwrap();
    let text = |sql: &str| c.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(text("PRAGMA journal_mode"), "wal");
    assert_eq!(
        text("SELECT group_concat(name || ':' || ifnull(sql, ''), '|') FROM sqlite_master"),
        "data:CREATE TABLE data ( userid TEXT PRIMARY KEY, info BLOB, updated INTEGER )|sqlite_autoindex_data_1:"
    );
    assert_eq!(text("SELECT userid FROM data WHERE typeof(info) = 'blob' AND typeof(updated) = 'integer'"), "76561190000000000");
    assert_eq!(c.query_row("SELECT info FROM data", [], |r| r.get::<_, Vec<u8>>(0)).unwrap(), info);
    for (pragma, vanilla) in [("user_version", 0), ("application_id", 0), ("page_size", 4096), ("auto_vacuum", 0), ("schema_version", 1)] {
        assert_eq!(c.query_row(&format!("PRAGMA {pragma}"), [], |r| r.get::<_, i64>(0)).unwrap(), vanilla, "{pragma}");
    }
    drop(c);
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn unlockall_takes_every_craftable_blueprint_in_list_order() {
    let mut l = Lab::new();
    let player = l.player;
    crate::blueprints::player::unlock_all(l.c.h.sim.world_mut(), player);
    let out = l.c.h.advance(NET);
    assert_eq!(Lab::sent(&out), Some(vec![HATCHET, PICKAXE, BOLT, super::benches::SPEAR]));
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
    let out = l.study(uid);
    assert_eq!(Lab::sent(&out), Some(vec![PICKAXE]));
    assert_eq!(l.c.amount(BP_BASE), 1, "one of the two is used");
    l.study(uid);
    assert_eq!(l.c.amount(BP_BASE), 1, "already unlocked: kept");
    assert!(l.can_craft(PICKAXE));
}

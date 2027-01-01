//! A `WeaponRack`'s RPCs from a client: the updates of the rack they send, a gun loaded on it, a worn backpack put on it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use super::snowball_gun;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER, update_active_item};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::gather::give::create;
use crate::guns::magazine::Magazine;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use crate::truth::ItemDefinitions;

const RACK: u32 = 602_299_960;
const BLUNDERBUSS: i32 = -880_412_831;
const AXE: i32 = -262_590_403;
const BACKPACK: i32 = -907_422_733;
/// The weapon's middle, as the client sends it.
const CELL: i32 = 55;
const ITEMS: &str = r#"[{"itemid":-880412831,"shortname":"blunderbuss","stackable":1,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[]},
 {"itemid":-262590403,"shortname":"axe.salvaged","stackable":1,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[]},
 {"itemid":-907422733,"shortname":"largebackpack","stackable":1,"flags":"Backpack","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[]}]"#;

/// entities.json's weaponrack_tall.deployed.
fn content() -> Content {
    let mut files = truth_files();
    snowball_gun::add_gun(&mut files);
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let fields = json!({"Capacity": 50, "CustomRackType": "None", "GridCellCountX": 10, "GridCellCountY": 15, "Type": "Board",
        "allowedContents": "-1", "inventorySlots": 30, "startHealth": 200.0});
    let chain = ["WeaponRack", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    list.push(json!({"prefabID": RACK, "path": "assets/test/rack.prefab", "type": "WeaponRack", "typeChain": chain, "fields": fields, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    let bounds = json!({"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": 0.5, "y": 0.5, "z": 0.5}});
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": RACK, "path": "assets/test/rack.prefab", "bounds": bounds, "components": []}));
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

struct Racked {
    h: Harness,
    me: Entity,
    rack: Entity,
    id: u64,
}

impl Racked {
    fn hold(&mut self, item: i32) {
        let w = self.h.sim.world_mut();
        let i = create(w, item, 1).unwrap();
        let uid = i.uid;
        w.get_mut::<PlayerInventory>(self.me).unwrap().containers.0[BELT].insert(i).unwrap();
        update_active_item(w, self.me, uid);
    }

    /// An RPC with two ints, and the frame it is handled in.
    fn call(&mut self, key: &str, args: [i32; 2]) -> Vec<NetCommand> {
        let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
        let args = args.map(i32::to_le_bytes).concat();
        self.h.send(1, RpcMessage { entity: self.id, name_id, args }.encode().unwrap())
    }

    fn put(&mut self, item: i32, container: usize, slot: i32) {
        let w = self.h.sim.world_mut();
        let mut i = create(w, item, 1).unwrap();
        i.position = slot;
        w.get_mut::<PlayerInventory>(self.me).unwrap().containers.0[container].insert(i).unwrap();
    }

    /// An RPC with `cell` and `rotation`: how often the rack itself was sent.
    fn updates(&mut self, key: &str, cell: i32, rotation: i32) -> usize {
        let mut out = self.call(key, [cell, rotation]);
        out.extend(self.h.advance(Duration::from_millis(200)));
        let own = |p: &Packet| matches!(p, Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|n| n.uid.0 == self.id));
        packets(&out, 1).iter().filter(|p| own(p)).count()
    }

    fn mounted(&self) -> Vec<i32> {
        self.h.sim.world().get::<LootInventory>(self.rack).unwrap().0.items.iter().map(|i| i.itemid).collect()
    }
}

/// `None` without the truth dump (racks.json).
fn racked() -> Option<Racked> {
    let truth = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947");
    if !truth.join("racks.json").exists() {
        eprintln!("skipped: no racks.json (task truth)");
        return None;
    }
    Some(racked_in(truth))
}

fn racked_in(truth: PathBuf) -> Racked {
    let mut h = Harness::with_content(|c| c.truth = truth, content());
    h.join(1, 7);
    let me = player(&h, 1);
    let at = crate::entity::bounds::position(h.sim.world(), me).unwrap();
    h.wake(1, Vec3::new(at.x, at.y, at.z));
    let w = h.sim.world_mut();
    let extra = ItemDefinitions::from_json(ITEMS, w.resource(), &HashMap::new()).unwrap();
    let defs: Vec<_> = w.resource::<ItemDefinitions>().iter().chain(extra.iter()).cloned().collect();
    w.insert_resource(ItemDefinitions::new(defs));
    let one = Vec3::new(1.0, 1.0, 1.0);
    let rack = crate::entity::spawn::spawn_prefab(w, RACK, Vec3::new(at.x + 1.0, at.y + 1.0, at.z), Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, rack);
    let id = w.get::<Networkable>(rack).unwrap().id.0;
    h.advance(Duration::from_millis(1500));
    Racked { h, me, rack, id }
}

#[test]
fn a_server_without_racks_json_leaves_the_next_ones_racks() {
    let mut empty = racked_in("/nonexistent".into());
    empty.hold(BLUNDERBUSS);
    empty.updates("WeaponRack.ReqMountWeapon", CELL, 0);
    assert!(empty.mounted().is_empty());
    let Some(mut r) = racked() else { return };
    r.hold(BLUNDERBUSS);
    r.updates("WeaponRack.ReqMountWeapon", CELL, 0);
    assert_eq!(r.mounted(), [BLUNDERBUSS]);
}

#[test]
fn a_swap_sends_the_rack_for_the_weapon_given_and_again_for_the_one_mounted() {
    let Some(mut r) = racked() else { return };
    r.hold(BLUNDERBUSS);
    assert_eq!(r.updates("WeaponRack.ReqMountWeapon", CELL, 0), 1);
    assert_eq!(r.mounted(), [BLUNDERBUSS]);
    r.hold(AXE);
    // GivePlayerWeapon keeps `sendUpdate` true, then SwapPlayerWeapon's own SendNetworkUpdateImmediate
    assert_eq!(r.updates("WeaponRack.ReqSwapWeapon", CELL, 0), 2);
    assert_eq!(r.mounted(), [AXE]);
}

/// `LoadWeaponAmmo` turns the snowball the client names into the snowball gun's ammo.
#[test]
fn a_snowball_loads_the_gun_on_the_rack() {
    let Some(mut r) = racked() else { return };
    r.hold(snowball_gun::GUN);
    r.updates("WeaponRack.ReqMountWeapon", CELL, 0);
    assert_eq!(r.mounted(), [snowball_gun::GUN]);
    r.put(snowball_gun::SNOWBALL, MAIN, 0);
    r.call("WeaponRack.LoadWeaponAmmo", [CELL, snowball_gun::SNOWBALL]);
    let w = r.h.sim.world();
    let held = w.get::<LootInventory>(r.rack).unwrap().0.items[0].held_entity;
    let m = w.get::<Magazine>(w.resource::<NetIndex>().0[&NetId(held)]).unwrap();
    assert_eq!((m.contents, m.ammo_type), (50, snowball_gun::AMMO));
    assert!(w.get::<PlayerInventory>(r.me).unwrap().containers.0[MAIN].items.is_empty());
}

/// accept-silent-v1 47.02 s: `OnClothingChanged` sends the wear container in the frame the backpack leaves it, not with
/// the next InventoryUpdate.
#[test]
fn a_backpack_put_on_the_rack_leaves_the_worn_items_at_once() {
    let Some(mut r) = racked() else { return };
    r.put(BACKPACK, WEAR, 7);
    r.h.advance(Duration::from_millis(200));
    let next = r.h.sim.world().get::<PlayerInventory>(r.me).unwrap().next_update.unwrap();
    assert!(next > r.h.now.as_secs_f32(), "no InventoryUpdate is due with the RPC");
    let out = r.call("WeaponRack.ReqMountBackSlot", [CELL, 0]);
    assert_eq!(r.mounted(), [BACKPACK]);
    let sent = packets(&out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(m) if m.name_id == UPDATED_ITEM_CONTAINER)).count();
    assert_eq!(sent, 1);
}

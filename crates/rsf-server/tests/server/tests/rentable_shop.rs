//! A rentable shop through its player commands: rent and open, the refusals, the customers' panel, the save.

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{SCRAP, call, content_with};
use crate::base::flags::{LOCKED, ON, RESERVED3, RESERVED11};
use crate::building::pay::get_amount;
use crate::children::parent_of;
use crate::deployable::ctx;
use crate::deployable::rentable::{RentableShop, vars};
use crate::deployable::signs::access;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::sync_vars::SentLog;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::math::Vec3;
use crate::npc::shopkeeper::VendingRef;
use crate::persist::load::SavedRecord;

pub(super) const SHOP: u32 = 0x7712_0001;
const SIGN: u32 = 0x7712_0002;
const MACHINE: u32 = 0x7712_0003;
const KEEPER: u32 = 0x7712_0004;
pub(super) const VICTORY: u32 = 0x7712_0005;
pub(super) const OPEN: &str = "RentableShop.Server_OpenStore";
const CUSTOMERS: &str = "RentableShop.Server_Shop";

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    let calls = |open: bool| {
        let set = |path: &str, on: bool| json!({"type": "GameObject", "method": "SetActive", "path": path, "bool": on});
        json!([set("ShopOpenRoot", open), set("ShopClosedRoot", !open)])
    };
    let toggle = json!({"$type": "EntityFlag_Toggle", "$path": "", "flag": "On", "flagCheck": "All", "notFlag": "0", "runServerside": true,
        "$onFlagEnabled": calls(true), "$onFlagDisabled": calls(false)});
    components.push(json!({"prefabID": SHOP, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [toggle],
        "bounds": {"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.5, "y": 0.5, "z": 0.2}}}));
    entities.push(json!({"prefabID": SHOP, "path": "assets/test/rentable_shop.prefab", "type": "RentableShop", "flags": 0,
        "typeChain": ["RentableShop", "BaseEntity"],
        "fields": {"VendingMachinePrefab": "assets/test/shop_vm.prefab", "ShopkeeperPrefab": "assets/test/keeper.prefab"}}));
    entities.push(json!({"prefabID": SIGN, "path": "assets/test/shop_sign.prefab", "type": "Signage", "flags": 0,
        "typeChain": ["Signage", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    entities.push(json!({"prefabID": MACHINE, "path": "assets/test/shop_vm.prefab", "type": "RentableShopVendingMachine", "flags": 0,
        "typeChain": ["RentableShopVendingMachine", "InvisibleVendingMachine", "NPCVendingMachine", "VendingMachine", "ContainerIOEntity",
            "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "ioType": "Electric", "PowerConsumption": 5, "inputs": [], "outputs": [], "numSlots": 30, "allowedContents": "0", "lootPanelName": "rentableshopinventory",
            "localDropPosition": {"x": 0.0, "y": 0.0, "z": 0.0}, "BannedItemsList": "ItemListScriptableObject:Banned"}}));
    entities.push(json!({"prefabID": KEEPER, "path": "assets/test/keeper.prefab", "type": "NPCShopKeeper", "flags": 0,
        "typeChain": ["NPCShopKeeper", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
}

pub(super) struct Street {
    pub f: Fight,
    pub a: Entity,
    pub shop: Entity,
    pub sign: Entity,
}

impl Street {
    /// A 1 m in front of a free shop, with `scrap`.
    pub fn new(scrap: i32) -> Self {
        Self::with(scrap, |_| {})
    }

    pub fn with(scrap: i32, edit: impl FnOnce(&mut crate::sim::Content)) -> Self {
        let mut content = content_with(add_prefabs);
        edit(&mut content);
        let banned = json!({"ItemListScriptableObject:Banned": {"Items": ["item:sulfur"]},
            "GestureCollection:GestureCollection": {"AllGestures": ["GestureConfig:Victory"]},
            "GestureConfig:Victory": {"gestureId": VICTORY, "convarName": "victory", "duration": 3.0, "animationType": "OneShot",
                "gestureType": "Player", "actionType": "None", "playerModelLayer": "UpperBody", "hideInWheel": false,
                "canDuckDuringGesture": false, "hasMultiplayerInteraction": false, "forceUnlock": true, "dlcItem": null, "inventoryItem": null}});
        content.truth.prefabs.scriptables = crate::truth::scriptables::Scriptables::from_json(&banned.to_string()).unwrap().into();
        let poses = json!({"prefabs": [{"path": "assets/test/rentable_shop.prefab", "prefabID": SHOP, "fields": {"ShopkeeperSpawnPoint":
            {"activeSelf": true, "localPosition": ["00000000", "00000000", "3f800000"], "localRotation": ["00000000", "00000000", "00000000", "3f800000"],
                "lossyScale": ["3f800000", "3f800000", "3f800000"], "path": "ShopkeeperSpawnPoint", "type": "Transform"}}}]});
        content.truth.prefabs.field_poses = crate::truth::field_poses::FieldPoses::from_json(&poses.to_string()).unwrap().into();
        let mut f = Fight::with(content);
        let a = player(&f.h, 1);
        let p = f.a_pos;
        let w = f.h.sim.world_mut();
        w.insert_resource(SentLog::default());
        let shop = spawn(w, SHOP, Vec3::new(p.x, p.y, p.z + 1.0), None);
        let sign = spawn(w, SIGN, Vec3::new(p.x, p.y + 2.0, p.z + 1.0), Some(shop));
        if scrap > 0 {
            let purse = crate::item_create::create(w, SCRAP, scrap).unwrap();
            crate::gather::give::give_item(w, a, purse, crate::gather::give::GiveReason::Generic);
        }
        Self { f, a, shop, sign }
    }

    pub fn w(&mut self) -> &mut World {
        self.f.h.sim.world_mut()
    }

    pub fn call(&mut self, shop: Entity, key: &str) -> Vec<Packet> {
        let shop = id(self.f.h.sim.world(), shop);
        packets(&call(&mut self.f, shop, key, Vec::new()), 1)
    }

    fn scrap(&mut self) -> i32 {
        let a = self.a;
        get_amount(self.w(), a, SCRAP)
    }

    fn rented(&mut self) -> bool {
        let shop = self.shop;
        ctx::has(self.w(), shop, ON)
    }

    pub fn machine(&mut self) -> Entity {
        let shop = self.shop;
        vars::machine(self.w(), shop).expect("the shop's machine")
    }
}

#[test]
fn a_player_rents_a_shop_and_it_opens_with_a_machine_a_keeper_and_their_sign() {
    let mut s = Street::new(300);
    let (shop, sign, a) = (s.shop, s.sign, s.a);
    s.call(shop, OPEN);
    assert!(s.rented());
    let vm = s.machine();
    let w = s.w();
    let me = ctx::userid(w, a);
    assert_eq!(vars::owner(w, shop), me);
    assert_eq!(parent_of(w, vm), Some(shop));
    let (keeper, _) = w.query::<(Entity, &VendingRef)>().iter(w).find(|(_, r)| r.0 == vm).expect("the keeper");
    assert_eq!(parent_of(w, keeper), Some(shop));
    assert!(ctx::has(w, vm, RESERVED11), "the machine knows its keeper");
    assert!(ctx::has(w, sign, LOCKED | RESERVED3));
    assert_eq!(access::owner(w, sign), me);
    let stock: Vec<_> = w.get::<LootInventory>(vm).unwrap().0.items.iter().map(|i| (i.itemid, i.amount)).collect();
    assert_eq!(stock, [(SCRAP, 120)], "12 h of rent");
    assert_eq!(s.scrap(), 80, "the fee of 100 and the rent of 120 are gone");
}

#[test]
fn the_four_sync_vars_go_out_in_vanillas_order() {
    let mut s = Street::new(300);
    let shop = s.shop;
    s.call(shop, OPEN);
    let vm = s.machine();
    s.f.h.advance_updates();
    let w = s.w();
    let (keeper, _) = w.query::<(Entity, &VendingRef)>().iter(w).find(|(_, r)| r.0 == vm).unwrap();
    let ids = [id(w, keeper), id(w, vm), vars::owner(w, shop)];
    let want: Vec<u8> = ids.iter().flat_map(|i| i.to_le_bytes()).collect();
    let net = id(w, shop);
    let sent: Vec<_> = w.resource::<SentLog>().0.iter().filter(|(e, ..)| *e == net).map(|(_, m, v)| (*m, v.clone())).collect();
    assert_eq!(sent, [(0b111, want.clone())], "the multiplier hasn't changed");
    let saved = w.get::<Restored>(shop).unwrap().0.base_entity.as_ref().unwrap().sync_vars.clone();
    assert_eq!(saved, Some([want, 1.0f32.to_le_bytes().to_vec()].concat()));
}

#[test]
fn too_little_scrap_opens_nothing() {
    let mut s = Street::new(219);
    let shop = s.shop;
    s.call(shop, OPEN);
    assert!(!s.rented());
    assert_eq!(s.scrap(), 219);
    let p = s.f.a_pos;
    let w = s.w();
    assert_eq!(vars::machine(w, shop), None);
    let second = spawn(w, SHOP, Vec3::new(p.x + 1.0, p.y, p.z + 1.0), None);
    assert_eq!([shop, second].map(|e| w.get::<RentableShop>(e).unwrap().number), [1, 2]);
    let one = crate::item_create::create(w, SCRAP, 1).unwrap();
    let a = s.a;
    crate::gather::give::give_item(s.w(), a, one, crate::gather::give::GiveReason::Generic);
    s.f.h.advance(std::time::Duration::from_secs(2));
    s.call(shop, OPEN);
    assert!(s.rented(), "220 is enough");
    assert_eq!(s.scrap(), 0);
}

#[test]
fn a_second_shop_is_refused_with_a_toast() {
    let mut s = Street::new(1000);
    let (shop, p) = (s.shop, s.f.a_pos);
    s.call(shop, OPEN);
    let second = spawn(s.w(), SHOP, Vec3::new(p.x + 1.0, p.y, p.z + 1.0), None);
    let left = s.scrap();
    s.f.h.advance(std::time::Duration::from_secs(1));
    let out = s.call(second, OPEN);
    let toast = out.iter().any(|p| matches!(p, Packet::ConsoleCommandS2C(c) if format!("{c:?}").contains("rentable_shop_one_shop_allowed")));
    assert!(toast, "no toast in {out:?}");
    assert!(!ctx::has(s.w(), second, ON));
    assert_eq!(s.scrap(), left);
}

#[test]
fn a_customer_opens_the_shops_machine() {
    let mut s = Street::new(300);
    let shop = s.shop;
    s.call(shop, CUSTOMERS);
    let a = s.a;
    assert!(s.w().get::<Looting>(a).is_none(), "a free shop has nothing to open");
    s.call(shop, OPEN);
    s.f.h.advance(std::time::Duration::from_secs(1));
    s.call(shop, CUSTOMERS);
    let vm = s.machine();
    assert_eq!(s.w().get::<Looting>(a).and_then(|l| l.source), Some(vm));
}

#[test]
fn a_rented_shop_comes_back_from_the_save() {
    let mut s = Street::new(300);
    let (shop, p) = (s.shop, s.f.a_pos);
    s.call(shop, OPEN);
    s.f.h.advance(std::time::Duration::from_secs(5));
    let w = s.w();
    let mut msg = w.get::<Restored>(shop).unwrap().0.clone();
    crate::deployable::save(w, shop, SaveInfo::disk(0.0, 0), &mut msg);
    let m = msg.rentable_shop.as_deref().expect("RentableShop.Save");
    assert_eq!((m.shop_number, m.next_rent_due), (1, 3600.0));
    assert!(m.time_since_shop_opened >= 5.0, "{}", m.time_since_shop_opened);
    let open_for = m.time_since_shop_opened;
    let owner = vars::owner(w, shop);
    let copy = crate::entity::spawn::spawn_prefab(w, SHOP, Vec3::new(p.x + 1.0, p.y, p.z), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    w.entity_mut(copy).insert((Restored(msg.clone()), SavedRecord(Box::new(msg))));
    w.insert_resource(crate::stability::LoadingSave);
    crate::lifecycle::server_init(w, copy);
    w.remove_resource::<crate::stability::LoadingSave>();
    let now = ctx::now(w);
    let back = w.get::<RentableShop>(copy).unwrap();
    assert_eq!((back.number, back.next_rent_due, now - back.opened_at), (1, 3600.0, open_for));
    assert_eq!(vars::owner(w, copy), owner);
}

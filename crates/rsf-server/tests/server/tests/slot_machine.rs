//! The casino's slot machine: deposit, multiplier, spin and payout from the seat.

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{SCRAP, call, content_with};
use super::restrained::at;
use crate::base::flags::{self, RESERVED1, RESERVED2};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::math::Vec3;
use crate::truth::scriptables::Scriptables;

const MACHINE: u32 = 0x7710_0001;
const STORAGE: u32 = 0x7710_0002;
const ON_SPIN: u32 = 0x7710_0101;
const UPDATE_AMOUNT: u32 = 0x7710_0102;
const SPIN: &str = "SlotMachine.RPC_Spin";
const DEPOSIT: &str = "SlotMachine.RPC_Deposit";
const MULTIPLIER: &str = "SlotMachine.Server_RequestMultiplierChange";
const LOSING: usize = 2;
const JACKPOT: usize = 6;
const FRAGS: usize = 3;

fn add_prefabs(entities: &mut Vec<Value>, _: &mut Vec<Value>) {
    entities.push(json!({"prefabID": MACHINE, "path": "assets/test/slotmachine.prefab", "type": "SlotMachine", "flags": 0,
        "typeChain": ["SlotMachine", "BaseMountable", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "maxMountDistance": 2.0, "PayoutSettings": "SlotMachinePayoutSettings:Payouts", "SpinDuration": 2.5}}));
    entities.push(json!({"prefabID": STORAGE, "path": "assets/test/slotmachinestorage.prefab", "type": "SlotMachineStorage", "flags": 0,
        "typeChain": ["SlotMachineStorage", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 2, "isLootable": true, "mustBeMountedToUse": true,
            "allowedContents": "0", "allowedItem": "item:scrap", "onlyAcceptCategory": "All", "panelName": "slotmachine"}}));
}

/// Every stop of the reels on `face`.
fn settings(face: usize) -> Value {
    let item = |n: f32| json!({"amount": n, "isBP": false, "itemDef": "item:scrap"});
    let mut faces = [0; 16];
    faces[face] = 330;
    json!({"SlotMachinePayoutSettings:Payouts": {
        "DefaultWinEffect": "assets/test/payout.prefab", "SpinCost": item(2.0), "TotalStops": 330, "VirtualFaces": faces,
        "FacePayouts": [{"Item": item(5.0), "Result": FRAGS}],
        "Payouts": [
            {"Item": item(15.0), "OverrideWinEffect": "assets/test/jackpot.prefab", "Result1": 6, "Result2": 6, "Result3": 6},
            {"Item": item(80.0), "OverrideWinEffect": null, "Result1": 3, "Result2": 3, "Result3": 3}]}})
}

struct Casino {
    f: Fight,
    a: Entity,
    machine: Entity,
    storage: Entity,
}

impl Casino {
    /// A seated at a machine holding `scrap`.
    fn new(face: usize, scrap: i32) -> Self {
        let mut content = content_with(add_prefabs);
        content.truth.prefabs.scriptables = Scriptables::from_json(&settings(face).to_string()).unwrap().into();
        content.truth.pool.insert("RPC_OnSpin", ON_SPIN);
        content.truth.pool.insert("RPC_UpdateAmount", UPDATE_AMOUNT);
        let mut f = Fight::with(content);
        let a = player(&f.h, 1);
        let pos = f.a_pos;
        let w = f.h.sim.world_mut();
        let here = Vec3::new(pos.x, pos.y, pos.z + 1.0);
        let machine = spawn(w, MACHINE, here, None);
        let storage = spawn(w, STORAGE, here, Some(machine));
        crate::vehicle::mount::mount_player(w, a, machine, pos);
        let mut c = Self { f, a, machine, storage };
        if scrap > 0 {
            let item = crate::item_create::create(c.w(), SCRAP, scrap).unwrap();
            let storage = c.storage;
            c.w().get_mut::<LootInventory>(storage).unwrap().0.insert(item).unwrap();
        }
        c
    }

    fn w(&mut self) -> &mut World {
        self.f.h.sim.world_mut()
    }

    fn call(&mut self, key: &str) -> Vec<Packet> {
        let machine = self.machine;
        packets(&at(&mut self.f, machine, key), 1)
    }

    fn multiply(&mut self, by: i32) {
        let machine = id(self.f.h.sim.world(), self.machine);
        call(&mut self.f, machine, MULTIPLIER, by.to_le_bytes().to_vec());
        self.f.wait(0.3);
    }

    fn amount(&self, slot: i32) -> i32 {
        let c = &self.f.h.sim.world().get::<LootInventory>(self.storage).unwrap().0;
        c.slot(slot).map_or(0, |i| c.items[i].amount)
    }

    fn has(&self, flag: i32) -> bool {
        flags::has(self.f.h.sim.world(), self.machine, flag)
    }

    fn state(&self) -> rsf_proto::generated::protobuf::SlotMachine {
        self.f.h.sim.world().get::<Restored>(self.machine).unwrap().0.slot_machine.as_deref().cloned().unwrap_or_default()
    }

    fn scrap_carried(&self) -> i32 {
        let inv = self.f.h.sim.world().get::<PlayerInventory>(self.a).unwrap();
        inv.containers.0[crate::item::moves::MAIN].items.iter().filter(|i| i.itemid == SCRAP).map(|i| i.amount).sum()
    }
}

fn heard(ps: &[Packet], rpc: u32) -> Vec<Vec<u8>> {
    ps.iter().filter_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == rpc => Some(r.args.clone()),
        _ => None,
    }).collect()
}

#[test]
fn a_spin_costs_two_scrap_and_pays_after_the_reels_stop() {
    let mut c = Casino::new(JACKPOT, 10);
    let ps = c.call(SPIN);
    assert_eq!((c.amount(0), c.amount(1)), (8, 0));
    assert_eq!(heard(&ps, ON_SPIN), [[6, 6, 6]]);
    assert_eq!(heard(&ps, UPDATE_AMOUNT), [8i32.to_le_bytes()]);
    assert!(c.has(RESERVED2) && c.has(RESERVED1));
    let s = c.state();
    assert_eq!((s.new_result1, s.new_result2, s.new_result3, s.old_result1), (6, 6, 6, 0));
    c.f.wait(2.0);
    assert_eq!(c.amount(1), 0, "still turning");
    c.f.wait(0.7);
    assert_eq!(c.amount(1), 15);
    assert!(c.has(RESERVED2), "a jackpot's effect holds the reels 4 s");
    c.f.wait(4.1);
    assert!(!c.has(RESERVED2));
}

#[test]
fn no_second_spin_while_the_reels_turn() {
    let mut c = Casino::new(LOSING, 10);
    c.call(SPIN);
    c.f.wait(0.5);
    assert!(heard(&c.call(SPIN), ON_SPIN).is_empty());
    assert_eq!(c.amount(0), 8);
    c.f.wait(2.5);
    assert_eq!(c.amount(1), 0, "a losing face");
    assert!(!c.has(RESERVED2), "a loss frees the reels at once");
    c.call(SPIN);
    assert_eq!(c.amount(0), 6);
}

#[test]
fn an_admin_forces_a_payout() {
    let mut c = Casino::new(LOSING, 10);
    let vars = r#"[{"fullName":"slotmachine.forcepayoutindex","current":"1","type":"Int32","flags":["ServerAdmin"],"variable":true}]"#;
    c.w().insert_resource(crate::conn::convars::ConsoleVars::from_json(vars).unwrap());
    assert_eq!(heard(&c.call(SPIN), ON_SPIN), [[3, 3, 3]]);
}

#[test]
fn the_multiplier_raises_cost_and_payout_and_face_bonuses_add() {
    let mut c = Casino::new(FRAGS, 10);
    c.multiply(9);
    assert_eq!(c.state().multiplier, 5, "clamped to 5");
    c.multiply(3);
    c.call(SPIN);
    assert_eq!(c.amount(0), 4);
    assert!(!c.has(RESERVED1), "4 scrap pay no spin of 6");
    c.f.wait(2.7);
    assert_eq!(c.amount(1), (80 + 15) * 3);
    assert!(!c.has(RESERVED2), "the default effect does not hold the reels");
}

#[test]
fn a_spin_needs_enough_scrap_and_the_seat() {
    let mut c = Casino::new(JACKPOT, 1);
    assert!(heard(&c.call(SPIN), ON_SPIN).is_empty());
    assert_eq!(c.amount(0), 1);
    let mut c = Casino::new(JACKPOT, 10);
    let (a, machine) = (c.a, c.machine);
    crate::vehicle::dismount::dismount_player_lite(c.w(), a, machine);
    assert!(heard(&c.call(SPIN), ON_SPIN).is_empty());
    c.multiply(3);
    assert_ne!(c.state().multiplier, 3);
    assert_eq!(c.amount(0), 10);
}

#[test]
fn the_seated_player_deposits_scrap() {
    let mut c = Casino::new(JACKPOT, 0);
    let (a, storage) = (c.a, c.storage);
    let (uid, _) = super::metabolism_fixture::give(&mut c.f.h, 1, SCRAP, 7);
    c.call(DEPOSIT);
    assert_eq!(c.w().get::<Looting>(a).and_then(|l| l.source), Some(storage));
    let container = c.w().get::<LootInventory>(storage).unwrap().0.uid;
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(container.to_le_bytes());
    args.push(0);
    args.extend(7u32.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    let me = id(c.f.h.sim.world(), a);
    let out = c.f.h.send(1, super::metabolism_fixture::rpc(me, MOVE_ITEM, args));
    assert_eq!(c.amount(0), 7);
    assert_eq!(heard(&packets(&out, 1), UPDATE_AMOUNT), [7i32.to_le_bytes()]);
    assert!(c.has(RESERVED1));
}

#[test]
fn getting_up_takes_the_winnings_along() {
    let mut c = Casino::new(JACKPOT, 4);
    c.call(DEPOSIT);
    c.call(SPIN);
    c.f.wait(2.7);
    assert_eq!((c.amount(1), c.scrap_carried()), (15, 0));
    let (a, machine) = (c.a, c.machine);
    crate::vehicle::dismount::dismount_player_lite(c.w(), a, machine);
    assert_eq!((c.amount(1), c.scrap_carried()), (0, 15));
    assert_eq!(c.amount(0), 2, "the stake stays");
    assert!(c.w().get::<Looting>(a).is_none_or(|l| l.send_at.is_none()), "no UpdateLoot to who has no loot open");
}

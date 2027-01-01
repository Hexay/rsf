//! `PlayerInventory.MoveItem` into a horse a player opened: gear into its equipment, things into its bags.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Payload, RpcMessage};

use super::base_harness::string_arg;
use super::horse_claim::{DOUBLE, SADDLEBAG, SINGLE, Stable};
use super::metabolism_fixture::{give, rpc};
use crate::base::flags::{self, RESERVED9};
use crate::entity::{Networkable, Transform};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::loot::panel::Looting;
use crate::vehicle::horse_inventory::HorseInventories;
use crate::vehicle::horse_inventory::loot::SERVER_OPEN_LOOT;

const MUSHROOM: i32 = -1_962_971_928;
const STORAGE: u64 = 9_000_011;
const EQUIPMENT: u64 = 9_000_012;

/// A horse with nothing on and its two containers.
fn stable() -> Stable {
    let mut s = Stable::new();
    let bag = |uid, slots, accept| ItemContainer::server_initialize(uid, slots, 0, 0, accept);
    let w = s.h.sim.world_mut();
    flags::set_local(w, s.horse, RESERVED9, false);
    w.entity_mut(s.horse).insert(HorseInventories(bag(STORAGE, 0, Accept::Any), bag(EQUIPMENT, 4, Accept::AnimalEquipment { saddle: true })));
    s
}

fn id(s: &Stable, e: Entity) -> u64 {
    s.h.sim.world().get::<Networkable>(e).unwrap().id.0
}

fn open(s: &mut Stable, which: &str) {
    let entity = id(s, s.horse);
    s.h.send(1, RpcMessage { entity, name_id: SERVER_OPEN_LOOT, args: string_arg(which) }.encode().unwrap());
}

fn put(s: &mut Stable, uid: u64, container: u64, slot: i8, amount: u32) {
    let mut args = [uid.to_le_bytes(), container.to_le_bytes()].concat();
    args.extend(slot.to_le_bytes());
    args.extend(amount.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    let me = id(s, s.me);
    s.h.send(1, rpc(me, MOVE_ITEM, args));
}

/// (slot, itemid, amount) in the bags and in the equipment.
fn held(s: &Stable) -> [Vec<(i32, i32, i32)>; 2] {
    let inv = s.h.sim.world().get::<HorseInventories>(s.horse).unwrap();
    [&inv.0, &inv.1].map(|c| c.items.iter().map(|i| (i.position, i.itemid, i.amount)).collect())
}

fn carries(s: &Stable, uid: u64) -> i32 {
    s.h.sim.world().get::<PlayerInventory>(s.me).unwrap().containers.item(uid).map_or(0, |i| i.amount)
}

#[test]
fn a_saddle_bag_put_on_a_horse_gives_it_slots_that_take_things() {
    let mut s = stable();
    let (bag, _) = give(&mut s.h, 1, SADDLEBAG, 1);
    let (food, _) = give(&mut s.h, 1, MUSHROOM, 5);
    open(&mut s, "");
    put(&mut s, bag, EQUIPMENT, 2, 1);
    assert_eq!((held(&s), carries(&s, bag)), ([vec![], vec![(2, SADDLEBAG, 1)]], 0));
    open(&mut s, "storage");
    put(&mut s, food, STORAGE, 3, 2);
    assert_eq!((held(&s)[0].clone(), carries(&s, food)), (vec![(3, MUSHROOM, 2)], 3), "part of a stack");
    put(&mut s, food, 0, -1, 3);
    assert_eq!((held(&s)[0].clone(), carries(&s, food)), (vec![(3, MUSHROOM, 5)], 0), "the rest by a quick move");
    let inside = s.h.sim.world().get::<HorseInventories>(s.horse).unwrap().0.items[0].uid;
    put(&mut s, inside, STORAGE, 7, 5);
    assert_eq!(held(&s)[0], [(7, MUSHROOM, 5)], "moved within the bags");
}

#[test]
fn a_horse_wears_gear_only_and_one_saddle() {
    let mut s = stable();
    let (food, _) = give(&mut s.h, 1, MUSHROOM, 5);
    let (single, _) = give(&mut s.h, 1, SINGLE, 1);
    let (double, _) = give(&mut s.h, 1, DOUBLE, 1);
    open(&mut s, "");
    put(&mut s, food, EQUIPMENT, 0, 5);
    put(&mut s, single, EQUIPMENT, 0, 1);
    for slot in [0, 1, -1] {
        put(&mut s, double, EQUIPMENT, slot, 1);
    }
    assert_eq!((held(&s), [food, single, double].map(|u| carries(&s, u))), ([vec![], vec![(0, SINGLE, 1)]], [5, 0, 1]));
}

#[test]
fn everyone_looting_the_horse_is_sent_the_change() {
    let mut s = stable();
    let (bag, _) = give(&mut s.h, 1, SADDLEBAG, 1);
    s.h.join(2, 8);
    let w = s.h.sim.world();
    let at = w.get::<Transform>(s.me).unwrap().position;
    let other = super::damage_fixture::player(&s.h, 2);
    s.h.wake(2, at);
    open(&mut s, "");
    let entity = id(&s, s.horse);
    s.h.send(2, RpcMessage { entity, name_id: SERVER_OPEN_LOOT, args: string_arg("") }.encode().unwrap());
    let due = |s: &Stable| s.h.sim.world().get::<Looting>(other).expect("loots too").send_at.is_some();
    for _ in 0..40 {
        s.h.advance(Duration::from_millis(50));
    }
    assert!(!due(&s), "nothing changed yet");
    put(&mut s, bag, EQUIPMENT, 2, 1);
    let sent = (0..10).any(|_| {
        let now = due(&s);
        s.h.advance(Duration::from_millis(10));
        now
    });
    assert!(sent, "the other looter's panel is due");
}

#[test]
fn a_horse_for_sale_takes_no_saddle() {
    let mut s = stable();
    flags::set_local(s.h.sim.world_mut(), s.horse, flags::RESERVED2, true);
    let (single, _) = give(&mut s.h, 1, SINGLE, 1);
    open(&mut s, "");
    put(&mut s, single, EQUIPMENT, 0, 1);
    assert_eq!((held(&s), carries(&s, single)), ([vec![], vec![]], 1));
}

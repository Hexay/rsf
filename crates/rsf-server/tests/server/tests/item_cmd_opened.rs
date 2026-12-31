//! `ItemCmd` on what lies in an oven, a mailbox, a shop front and a horse a client opened by its RPC (a car's trunk:
//! `car_lock_rpcs::contents`): eaten there, dropped in part, dropped whole.

use bevy_ecs::prelude::{Entity, World};
use rsf_net::{Payload, RpcMessage};

use super::base_fixture::FURNACE;
use super::base_harness::{base, deploy, origin_offset, player_id, rpc, rpc_from, string_arg};
use super::building::id_of;
use super::harness::Harness;
use super::horse_claim::Stable;
use super::privilege::entity;
use crate::entity::Networkable;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::world_item::WorldItem;
use crate::item::Item;
use crate::item::container::Accept;
use crate::item::ItemContainer;
use crate::loot::panel::{Looting, RPC_OPEN_LOOT};
use crate::loot::player_loot::{LootRef, container, with_mut};
use crate::vehicle::horse_inventory::HorseInventories;

/// RidableHorse.SERVER_OpenLoot.
const SERVER_OPEN_LOOT: u32 = 3_442_949_235;
const MUSHROOM: i32 = -1_962_971_928;

/// Player `player` of connection `conn`.
#[derive(Clone, Copy)]
pub(super) struct Who {
    pub conn: u64,
    pub player: Entity,
}

fn command(h: &mut Harness, who: Who, uid: u64, command: &str, amount: Option<i32>) {
    let id = h.sim.world().get::<Networkable>(who.player).unwrap().id.0;
    let mut args = [&uid.to_le_bytes()[..], &string_arg(command)].concat();
    if let Some(n) = amount {
        args.extend(n.to_le_bytes());
        args.extend(0f32.to_le_bytes());
    }
    h.send(who.conn, RpcMessage { entity: id, name_id: ITEM_CMD, args }.encode().unwrap());
}

/// Five mushrooms in the last slot of `r`, whatever it accepts from a player.
fn put(w: &mut World, r: LootRef) -> u64 {
    let slot = container(w, r).unwrap().capacity - 1;
    let item = Item { position: slot, ..crate::item_create::create(w, MUSHROOM, 5).unwrap() };
    let uid = item.uid;
    with_mut(w, r, |c| c.items.push(item)).unwrap();
    uid
}

fn left(w: &World, r: LootRef, uid: u64) -> Option<i32> {
    container(w, r).unwrap().items.iter().find(|i| i.uid == uid).map(|i| i.amount)
}

fn dropped(w: &mut World) -> Vec<i32> {
    let mut all: Vec<i32> = w.query::<&WorldItem>().iter(w).filter(|i| i.0.itemid == MUSHROOM).map(|i| i.0.amount).collect();
    all.sort_unstable();
    all
}

/// The containers `who` has open.
pub(super) fn open(h: &Harness, who: Who) -> Vec<LootRef> {
    h.sim.world().get::<Looting>(who.player).map(|l| l.containers.clone()).unwrap_or_default()
}

pub(super) fn is_used_and_dropped(h: &mut Harness, who: Who, r: LootRef) {
    let uid = put(h.sim.world_mut(), r);
    command(h, who, uid, "consume", None);
    assert_eq!(left(h.sim.world(), r, uid), Some(4), "{r:?}: one eaten");
    command(h, who, uid, "drop", Some(1));
    assert_eq!((left(h.sim.world(), r, uid), dropped(h.sim.world_mut())), (Some(3), vec![1]), "{r:?}: one dropped");
    assert!(h.sim.world().get::<Looting>(who.player).unwrap().send_at.is_some(), "{r:?}: the panel is due its update");
    command(h, who, uid, "drop", None);
    assert_eq!((left(h.sim.world(), r, uid), dropped(h.sim.world_mut())), (None, vec![1, 3]), "{r:?}: the rest dropped");
}

#[test]
fn food_in_an_opened_oven_is_eaten_and_dropped() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (oven, _) = deploy(&mut b, &f, "furnace", FURNACE, origin_offset());
    rpc(&mut b, id_of(&oven), RPC_OPEN_LOOT, Vec::new());
    let me = Who { conn: 1, player: b.player() };
    let e = entity(&b, id_of(&oven)).unwrap();
    assert_eq!(open(&b.h, me), [LootRef::Inventory(e)]);
    is_used_and_dropped(&mut b.h, me, LootRef::Inventory(e));
}

#[test]
fn food_in_a_mailbox_is_eaten_and_dropped_by_its_owner_and_a_visitor_only_reaches_the_input() {
    let (mut b, id, _) = super::mailbox_visitor::mailbox();
    let e = entity(&b, id).unwrap();
    let visitor = player_id(&b, 2);
    let visitor = Who { conn: 2, player: entity(&b, visitor).unwrap() };
    rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    assert_eq!(open(&b.h, visitor), [LootRef::Input(e)]);
    let stored = put(b.h.sim.world_mut(), LootRef::Inventory(e));
    command(&mut b.h, visitor, stored, "consume", None);
    command(&mut b.h, visitor, stored, "drop", None);
    assert_eq!(left(b.h.sim.world(), LootRef::Inventory(e), stored), Some(5), "the owner's");
    is_used_and_dropped(&mut b.h, visitor, LootRef::Input(e));
}

#[test]
fn food_in_an_owners_mailbox_is_eaten_and_dropped() {
    let (mut b, id, _) = super::mailbox_visitor::mailbox();
    let e = entity(&b, id).unwrap();
    rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let me = Who { conn: 1, player: b.player() };
    assert_eq!(open(&b.h, me), [LootRef::Inventory(e)]);
    is_used_and_dropped(&mut b.h, me, LootRef::Inventory(e));
}

#[test]
fn a_shops_customer_eats_and_drops_their_own_side_only() {
    let (mut b, id, e, player) = super::shop_front_players::shop();
    rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let me = Who { conn: 1, player };
    assert_eq!(open(&b.h, me), [LootRef::Inventory(e), LootRef::Customer(e)]);
    let theirs = put(b.h.sim.world_mut(), LootRef::Inventory(e));
    command(&mut b.h, me, theirs, "consume", None);
    command(&mut b.h, me, theirs, "drop", None);
    assert_eq!(left(b.h.sim.world(), LootRef::Inventory(e), theirs), Some(5), "the vendor's");
    is_used_and_dropped(&mut b.h, me, LootRef::Customer(e));
}

#[test]
fn food_in_an_opened_horses_bags_is_eaten_and_dropped() {
    let mut s = Stable::new();
    let w = s.h.sim.world_mut();
    let bag = |slots: i32, uid: u64| ItemContainer::server_initialize(uid, slots, 0, 0, Accept::Any);
    let mut worn = bag(4, 9_000_012);
    // its 12 slots stand as long as it is worn (EquipmentUpdate)
    worn.items.push(crate::item_create::create(w, super::horse_claim::SADDLEBAG, 1).unwrap());
    w.entity_mut(s.horse).insert(HorseInventories(bag(12, 9_000_011), worn));
    let id = w.get::<Networkable>(s.horse).unwrap().id.0;
    let me = Who { conn: 1, player: s.me };
    for storage in [false, true] {
        let args = string_arg(if storage { "storage" } else { "" });
        s.h.send(1, RpcMessage { entity: id, name_id: SERVER_OPEN_LOOT, args }.encode().unwrap());
        assert_eq!(open(&s.h, me), [LootRef::Horse(s.horse, storage)]);
    }
    is_used_and_dropped(&mut s.h, me, LootRef::Horse(s.horse, true));
}

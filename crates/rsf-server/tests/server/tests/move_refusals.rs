//! MoveItem out of someone else's container: what `ICanMoveFrom` and the locks refuse, and the same
//! move once nothing is in the way. Captured from vanilla: the gear box and the fuse box; the cuffs,
//! locked items, the workbench bin and the backpack follow its code only.

use std::sync::Arc;

use bevy_ecs::prelude::Entity;
use serde_json::json;

use super::damage_fixture::player;
use super::gun_mods::{GUN, LASER, LIGHT, PACK, PLAIN, SCOPE, harness, move_item};
use super::harness::*;
use super::metabolism_fixture::{give, health};
use crate::base::flags::{BaseFlags, RESERVED8, set_local};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::player_flags::pf;
use crate::entity::{NetId, NetIds, Networkable, Transform};
use crate::item::container::Accept;
use crate::item::moves::{BELT, MAIN};
use crate::item::{Item, ItemContainer, item_flags};
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::net::{ConnId, NetCommand};
use crate::truth::Prefabs;

const IS_ON: i32 = 2;
const SOURCE: u32 = 2_100_000 + SCOPE as u32;

fn retype(h: &mut Harness, prefab: u32, class: &str) {
    let mut prefabs = h.sim.world_mut().resource_mut::<Prefabs>();
    let p = prefabs.get_mut(prefab).unwrap();
    p.type_name = class.into();
    p.chain.insert(0, class.into());
    let io = json!({"lockInventoryWhenItemPresent": true, "lockOnlyWithPower": true});
    p.io = io.as_object().cloned().map(Arc::new);
}

fn made(h: &mut Harness, itemid: i32) -> Item {
    crate::item_create::create(h.sim.world_mut(), itemid, 1).unwrap()
}

/// An entity of `class` that conn 1 has open, with `items` in its slots.
fn open(h: &mut Harness, class: &str, items: Vec<(Item, i32)>) -> Entity {
    retype(h, SOURCE, class);
    let me = player(h, 1);
    let w = h.sim.world_mut();
    let [id, uid] = [(); 2].map(|()| w.resource_mut::<NetIds>().take().0);
    let mut c = ItemContainer::server_initialize(uid, 6, 0, 0, Accept::Any);
    c.allowed_items = vec![PLAIN];
    for (mut i, slot) in items {
        i.position = slot;
        c.items.push(i);
    }
    let net = Networkable { id: NetId(id), prefab_id: SOURCE, group: None, creation_frame: 0 };
    // where the looter stands on the ground: PlayerLoot ends 3 m from the eyes
    let at = Transform { position: w.get::<Transform>(me).unwrap().position, ..Default::default() };
    let src = w.spawn((net, at, BaseFlags(0), LootInventory(c))).id();
    w.entity_mut(me).insert(Looting { source: Some(src), send_at: None, containers: Vec::new() });
    src
}

fn take(h: &mut Harness, uid: u64) -> (bool, Vec<NetCommand>) {
    let main = inventory(h, 1).containers.0[MAIN].uid;
    let out = move_item(h, uid, main, -1);
    (inventory(h, 1).containers.item(uid).is_some(), out)
}

fn inventory(h: &Harness, conn: u64) -> &PlayerInventory {
    h.sim.world().get::<PlayerInventory>(player(h, conn)).unwrap()
}

fn refused(h: &mut Harness, uid: u64, phrase: &str) {
    let (taken, out) = take(h, uid);
    assert!(!taken, "{phrase}");
    assert!(packets(&out, 1).iter().any(|p| format!("{p:?}").contains(phrase)), "{phrase}");
}

fn taken(h: &mut Harness, uid: u64) {
    assert!(take(h, uid).0);
}

fn edit_item(h: &mut Harness, uid: u64, f: impl FnOnce(&mut Item)) {
    let p = player(h, 2);
    let mut inv = h.sim.world_mut().get_mut::<PlayerInventory>(p).unwrap();
    let (c, i) = inv.containers.find(uid).unwrap();
    f(&mut inv.containers.0[c].items[i]);
}

#[test]
fn a_restrained_player_keeps_only_the_locked_cuffs() {
    let mut h = harness();
    retype(&mut h, 2_100_000 + LIGHT as u32, "Handcuffs");
    let [cuffs, other] = [LIGHT, LASER].map(|id| give(&mut h, 2, id, 1).0);
    let (me, them) = (player(&h, 1), player(&h, 2));
    let w = h.sim.world_mut();
    let mut inv = w.get_mut::<PlayerInventory>(them).unwrap();
    let (c, i) = inv.containers.find(cuffs).unwrap();
    let mut item = inv.containers.0[c].items.remove(i);
    item.flags |= IS_ON;
    item.position = 0;
    inv.containers.0[BELT].items.retain(|i| i.position != 0);
    inv.containers.0[BELT].items.push(item);
    crate::entity::sash::set_player_flag(w, them, pf::IS_RESTRAINED, true);
    w.entity_mut(me).insert(Looting { source: Some(them), send_at: None, containers: Vec::new() });

    refused(&mut h, cuffs, "error.takingrestraintitem");
    taken(&mut h, other);
    crate::entity::sash::set_player_flag(h.sim.world_mut(), them, pf::IS_RESTRAINED, false);
    taken(&mut h, cuffs);
}

#[test]
fn a_locked_item_stays_with_a_looted_player_and_in_a_box() {
    let mut h = harness();
    let (uid, _) = give(&mut h, 2, LASER, 1);
    let (me, them) = (player(&h, 1), player(&h, 2));
    crate::entity::sash::set_player_flag(h.sim.world_mut(), them, pf::SLEEPING, true);
    h.sim.world_mut().entity_mut(me).insert(Looting { source: Some(them), send_at: None, containers: Vec::new() });
    edit_item(&mut h, uid, |i| i.flags |= item_flags::IS_LOCKED);
    assert!(!take(&mut h, uid).0);
    edit_item(&mut h, uid, |i| i.flags &= !item_flags::IS_LOCKED);
    taken(&mut h, uid);

    let (mut locked, free) = (made(&mut h, PLAIN), made(&mut h, PLAIN));
    locked.flags |= item_flags::IS_LOCKED;
    let uids = [locked.uid, free.uid];
    open(&mut h, "StorageContainer", vec![(locked, 0), (free, 1)]);
    assert!(!take(&mut h, uids[0]).0);
    taken(&mut h, uids[1]);
}

#[test]
fn a_gear_box_is_locked_only_while_powered() {
    let mut h = harness();
    let gear = made(&mut h, PLAIN);
    let uid = gear.uid;
    let src = open(&mut h, "ItemBasedFlowRestrictor", vec![(gear, 0)]);
    set_local(h.sim.world_mut(), src, RESERVED8, true);
    refused(&mut h, uid, "error.pull_locked");
    set_local(h.sim.world_mut(), src, RESERVED8, false);
    taken(&mut h, uid);
}

#[test]
fn a_fuse_is_not_taken_out_of_a_powergrid_box() {
    let mut h = harness();
    let fuse = made(&mut h, PLAIN);
    let uid = fuse.uid;
    open(&mut h, "PowergridFuseBox", vec![(fuse, 0)]);
    let me = player(&h, 1);
    let before = health(&h, me);
    refused(&mut h, uid, "fusebox.cannotremove");
    assert_eq!(health(&h, me), before - 2.0);

    let w = h.sim.world_mut();
    w.get_mut::<Player>(me).unwrap().flags |= pf::IS_ADMIN;
    crate::conn::connection_mut(w, ConnId(1)).unwrap().info.insert("global.god".into(), "True".into());
    refused(&mut h, uid, "fusebox.cannotremove");
    assert_eq!(health(&h, me), before - 2.0);
}

#[test]
fn a_workbench_keeps_a_recycle_bin_with_something_in_it() {
    let mut h = harness();
    let [mut full, mut low] = [(); 2].map(|()| made(&mut h, GUN));
    for bin in [&mut full, &mut low] {
        let inside = made(&mut h, LASER);
        bin.contents.as_mut().unwrap().insert(inside).unwrap();
    }
    let empty = made(&mut h, GUN);
    let uids = [&full, &empty, &low].map(|i| i.uid);
    open(&mut h, "Workbench", vec![(full, 2), (empty, 3), (low, 1)]);
    refused(&mut h, uids[0], "workbench.recyclebin.notempty");
    taken(&mut h, uids[1]);
    taken(&mut h, uids[2]);
}

#[test]
fn a_backpack_stays_in_a_world_item() {
    let mut h = harness();
    let (pack, other) = (made(&mut h, PACK), made(&mut h, PLAIN));
    let uids = [pack.uid, other.uid];
    open(&mut h, "WorldItem", vec![(pack, 0), (other, 1)]);
    refused(&mut h, uids[0], "error.notyourbackpack");
    taken(&mut h, uids[1]);
}

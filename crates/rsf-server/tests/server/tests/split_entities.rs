//! `Item.SplitItem` creates its part anew (`ItemManager.CreateByItemID`): the part has a tape or held entity of its own,
//! wherever the split goes, and one that is refused takes its entity with it.

use bevy_ecs::prelude::*;
use rsf_net::Packet;

use super::base_harness::container_updates;
use super::cassettes::{BOX, RECORDER_ITEM, TAPE_ITEM, Tape, heard, saved};
use super::damage_fixture::player;
use super::harness::packets;
use super::metabolism_fixture::{give, rpc};
use crate::deployable::ctx;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::entity::{NetId, NetIndex};
use crate::item::Item;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::net::NetCommand;

fn tape() -> (Tape, u64) {
    let t = Tape::new();
    let uid = t.uid;
    (t, uid)
}

/// Moves one of `item` to `slot` (-1: any) of `container`.
fn move_one(t: &mut Tape, item: u64, container: u64, slot: i8) -> Vec<NetCommand> {
    move_some(t, item, container, slot, 1)
}

/// `amount` 0: all of it.
fn move_some(t: &mut Tape, item: u64, container: u64, slot: i8, amount: u32) -> Vec<NetCommand> {
    let mut out = ask(t, item, container, slot, amount);
    out.extend(t.f.wait(0.3));
    out
}

/// What the request itself sends.
fn ask(t: &mut Tape, item: u64, container: u64, slot: i8, amount: u32) -> Vec<NetCommand> {
    let me = ctx::net_id(t.f.h.sim.world(), player(&t.f.h, 1));
    let args = [&item.to_le_bytes()[..], &container.to_le_bytes(), &slot.to_le_bytes(), &amount.to_le_bytes(), &[0; 4]].concat();
    t.f.h.send(1, rpc(me, MOVE_ITEM, args))
}

/// Every item of A's.
fn carried(t: &Tape) -> Vec<Item> {
    let inv = t.f.h.sim.world().get::<PlayerInventory>(player(&t.f.h, 1)).unwrap();
    inv.containers.0.iter().flat_map(|c| c.items.clone()).collect()
}

fn main_uid(t: &Tape) -> u64 {
    t.f.h.sim.world().get::<PlayerInventory>(player(&t.f.h, 1)).unwrap().containers.0[MAIN].uid
}

/// A's item `uid`, now a stack of two.
fn stack(t: &mut Tape, uid: u64) {
    let me = player(&t.f.h, 1);
    let mut inv = t.f.h.sim.world_mut().get_mut::<PlayerInventory>(me).unwrap();
    inv.containers.0.iter_mut().flat_map(|c| &mut c.items).find(|i| i.uid == uid).unwrap().amount = 2;
}

/// The stack `uid` out of A's hands into the opened `e`.
fn stack_in_box(t: &mut Tape, uid: u64, e: Entity) {
    stack(t, uid);
    let me = player(&t.f.h, 1);
    let w = t.f.h.sim.world_mut();
    let item = w.get_mut::<PlayerInventory>(me).unwrap().containers.0.iter_mut().find_map(|c| c.remove(uid)).unwrap();
    w.get_mut::<LootInventory>(e).unwrap().0.insert(Item { position: 0, ..item }).unwrap();
}

fn boxed(t: &Tape, e: Entity) -> Vec<Item> {
    t.f.h.sim.world().get::<LootInventory>(e).unwrap().0.items.clone()
}

fn tape_of(i: &Item) -> u64 {
    i.instance_data.as_ref().map_or(0, |d| d.sub_entity.0)
}

fn exists(t: &Tape, id: u64) -> bool {
    t.f.h.sim.world().resource::<NetIndex>().0.contains_key(&NetId(id))
}

#[test]
fn a_tape_split_into_a_box_plays_there() {
    let (mut t, uid) = tape();
    stack(&mut t, uid);
    let (e, container) = t.deployed(BOX);
    let out = move_one(&mut t, uid, container, -1);
    let inside = boxed(&t, e);
    let tape = tape_of(&inside[0]);
    assert!(tape != t.id && exists(&t, tape), "a tape of its own: {tape}");
    assert_eq!(heard(&out, 2), [("Client_OnCassetteInserted", tape)]);
    assert_eq!(saved(t.f.h.sim.world(), tape).cassette.unwrap().holder.0, ctx::net_id(t.f.h.sim.world(), e));
    let kept = carried(&t).into_iter().find(|i| i.uid == t.uid).unwrap();
    assert_eq!((kept.amount, tape_of(&kept)), (1, t.id));
}

#[test]
fn a_tape_split_out_of_a_box_leaves_the_other_playing() {
    let (mut t, uid) = tape();
    let (e, _) = t.deployed(BOX);
    stack_in_box(&mut t, uid, e);
    let main = main_uid(&t);
    move_one(&mut t, uid, main, -1);
    let taken = carried(&t).into_iter().find(|i| i.itemid == TAPE_ITEM).unwrap();
    let tape = tape_of(&taken);
    assert!(tape != t.id && exists(&t, tape), "a tape of its own: {tape}");
    assert_eq!(tape_of(&boxed(&t, e)[0]), t.id);
}

/// mf6-v1: `RemoveFromContainer` unparents it before `SetParent` gives it to the player.
#[test]
fn a_tape_taken_out_of_a_box_has_no_parent_before_the_player() {
    let (mut t, uid) = tape();
    let (_, container) = t.deployed(BOX);
    move_one(&mut t, uid, container, -1);
    let main = main_uid(&t);
    let out = move_one(&mut t, uid, main, -1);
    let me = ctx::net_id(t.f.h.sim.world(), player(&t.f.h, 1));
    let parent = |p| match p {
        Packet::Entities(e) if super::building::id_of(&e.entity) == t.id => Some(e.entity.parent.map_or(0, |p| p.uid.0)),
        _ => None,
    };
    let parents: Vec<u64> = packets(&out, 2).into_iter().filter_map(parent).collect();
    assert_eq!(parents, [0, me]);
}

#[test]
fn a_tape_split_onto_the_boxs_tape_swaps_with_one_of_its_own() {
    let (mut t, uid) = tape();
    let (e, container) = t.deployed(BOX);
    let (other, _) = give(&mut t.f.h, 1, TAPE_ITEM, 1);
    let was = tape_of(&carried(&t).into_iter().find(|i| i.uid == other).unwrap());
    move_one(&mut t, other, container, 0);
    stack(&mut t, uid);
    move_one(&mut t, uid, container, 0);
    let tape = tape_of(&boxed(&t, e)[0]);
    assert!(tape != t.id && tape != was && exists(&t, tape), "a tape of its own: {tape}");
}

#[test]
fn a_tape_split_within_the_inventory_has_its_own_entity() {
    let (mut t, uid) = tape();
    stack(&mut t, uid);
    let main = main_uid(&t);
    move_one(&mut t, uid, main, 20);
    let tapes: Vec<u64> = carried(&t).iter().filter(|i| i.itemid == TAPE_ITEM).map(tape_of).collect();
    assert_eq!(tapes.len(), 2);
    assert!(tapes[0] != tapes[1] && tapes.iter().all(|&id| exists(&t, id)), "{tapes:?}");
}

#[test]
fn a_part_the_box_has_no_room_for_leaves_no_entity() {
    let (mut t, uid) = tape();
    let (_, container) = t.deployed(BOX);
    let (other, _) = give(&mut t.f.h, 1, TAPE_ITEM, 1);
    move_one(&mut t, other, container, 0);
    stack(&mut t, uid);
    let entities = |t: &Tape| t.f.h.sim.world().resource::<NetIndex>().0.len();
    let before = entities(&t);
    let out = move_one(&mut t, uid, container, -1);
    let kept = carried(&t).into_iter().find(|i| i.uid == uid).unwrap();
    assert_eq!((kept.amount, entities(&t)), (2, before));
    // accept-more-v3: SplitItem already marked the stack dirty
    assert_eq!(container_updates(&packets(&out, 1)), 1);
}

/// accept-more-v3: the whole stack asked for, but the box takes one (`Clamp(num2, 1, maxStackSize)`).
#[test]
fn a_part_split_for_the_boxs_limit_and_refused_updates_the_stack() {
    let (mut t, uid) = tape();
    let (e, container) = t.deployed(BOX);
    t.f.h.sim.world_mut().get_mut::<LootInventory>(e).unwrap().0.max_stack_size = 1;
    let (other, _) = give(&mut t.f.h, 1, TAPE_ITEM, 1);
    move_some(&mut t, other, container, 0, 0);
    stack(&mut t, uid);
    let out = ask(&mut t, uid, container, -1, 0);
    let kept = carried(&t).into_iter().find(|i| i.uid == uid).unwrap();
    assert_eq!((kept.amount, container_updates(&packets(&out, 1))), (2, 1));
}

/// gather8-mutate-s10: both items of the swap leave the container, also within one.
#[test]
fn a_part_swapped_with_a_held_item_beside_it_takes_that_off_the_player_and_back() {
    let (mut t, uid) = tape();
    stack(&mut t, uid);
    let (recorder, held) = t.recorder;
    let me = player(&t.f.h, 1);
    let mut inv = t.f.h.sim.world_mut().get_mut::<PlayerInventory>(me).unwrap();
    let tapes = inv.containers.0.iter_mut().find_map(|c| c.remove(uid)).unwrap();
    let c = inv.containers.0.iter_mut().find(|c| c.find(recorder).is_some()).unwrap();
    let slot = c.items[c.find(recorder).unwrap()].position;
    let free = (0..c.capacity).find(|&s| c.slot(s).is_none()).unwrap();
    let container = c.uid;
    c.insert(Item { position: free, ..tapes }).unwrap();
    let out = move_one(&mut t, uid, container, slot as i8);
    let place = |id: u64| carried(&t).into_iter().find(|i| i.uid == id).unwrap().position;
    assert!(place(recorder) != slot && place(uid) == free);
    let left = packets(&out, 1).iter().any(|p| matches!(p, Packet::EntityDestroy(d) if d.id == held));
    assert!(left, "the recorder left the player");
}

#[test]
fn a_held_item_split_out_of_a_box_has_its_own_held_entity() {
    let mut t = Tape::new();
    let (e, _) = t.deployed(BOX);
    let (uid, held) = t.recorder;
    stack_in_box(&mut t, uid, e);
    let main = main_uid(&t);
    move_one(&mut t, uid, main, -1);
    let taken = carried(&t).into_iter().find(|i| i.itemid == RECORDER_ITEM).unwrap();
    assert!(taken.held_entity != held && exists(&t, taken.held_entity), "held entity {}", taken.held_entity);
    assert_eq!(boxed(&t, e)[0].held_entity, held);
}

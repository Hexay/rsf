//! `Item.UseItem` of a stack's last piece: its place in the belt stays taken until `ItemManager.DoRemoves`.

use rsf_net::Packet;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::UpdateItemContainer;

use super::base_fixture::CODE_LOCK;
use super::base_harness::*;
use super::base_lock::deploy_lock_packets;
use super::building::id_of;
use super::building_harness::*;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::item::ItemContainer;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::item::removes::{ItemRemoves, remove_player_item};
use crate::item::save::save_container;
use crate::sim::SimTime;

const FILLER: &str = "door.hinged.wood";

fn to_heartbeat(b: &Builder) -> u128 {
    let now = b.h.sim.world().resource::<SimTime>().now;
    b.h.sim.housekeeping.next().saturating_sub(now).as_millis()
}

fn container(b: &Builder, c: usize) -> &ItemContainer {
    &b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap().containers.0[c]
}

fn listed(b: &Builder, c: usize) -> Vec<u64> {
    container(b, c).items.iter().map(|i| i.uid).collect()
}

fn queued(b: &Builder) -> usize {
    b.h.sim.world().resource::<ItemRemoves>().0.len()
}

/// The belts sent in `ps`: each one's item uids.
fn belts(ps: &[Packet]) -> Vec<Vec<u64>> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER => UpdateItemContainer::decode(&r.args, rsf_proto::Limits::NONE).ok(),
            _ => None,
        })
        .filter(|u| u.r#type == BELT as i32)
        .map(|u| u.container[0].contents.iter().map(|i| i.uid.0).collect())
        .collect()
}

/// What 1.2 s send, frame by frame: the heartbeat's update goes out in the next frame.
fn past_heartbeat(b: &mut Builder) -> Vec<Packet> {
    (0..12).flat_map(|_| advance(b, 100)).collect()
}

/// A belt that was full until its code lock was just deployed, by RPC, right after a heartbeat.
struct Used {
    b: Builder,
    others: Vec<u64>,
    gone: u64,
    spare: u64,
    belt: u64,
    free: i8,
    sent: Vec<Packet>,
}

fn used_up() -> Used {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    advance(&mut b, 1000); // the door's own item leaves the belt
    while listed(&b, BELT).len() < 5 {
        b.give(FILLER, 1, BELT);
    }
    let others = listed(&b, BELT);
    let spare = b.give(FILLER, 1, MAIN).0;
    while to_heartbeat(&b) < 950 {
        advance(&mut b, 10);
    }
    let (_, sent) = deploy_lock_packets(&mut b, "lock.code", CODE_LOCK, id_of(&d));
    assert!(to_heartbeat(&b) > 300, "the heartbeat is still to come");
    let gone = listed(&b, BELT).into_iter().find(|u| !others.contains(u)).expect("the used-up lock is still listed");
    let c = container(&b, BELT);
    let (belt, free) = (c.uid, (0..6).find(|&s| c.slot(s).is_none()).unwrap() as i8);
    Used { b, others, gone, spare, belt, free, sent }
}

#[test]
fn a_full_belt_refuses_a_move_right_after_its_last_piece_was_used() {
    let Used { mut b, spare, belt, free, .. } = used_up();
    let ps = move_item(&mut b, 1, spare, belt, free, 1);
    assert!(listed(&b, MAIN).contains(&spare), "refused");
    assert_eq!((belts(&ps), queued(&b)), (vec![], 1), "a refused move flushes nothing");
}

#[test]
fn the_place_is_free_after_the_heartbeat() {
    let Used { mut b, others, spare, belt, free, .. } = used_up();
    let ps = past_heartbeat(&mut b);
    assert_eq!(listed(&b, BELT), others);
    assert_eq!(belts(&ps), [others], "one update when it leaves");
    let ps = move_item(&mut b, 1, spare, belt, free, 1);
    assert!(listed(&b, BELT).contains(&spare));
    assert!(belts(&ps).last().is_some_and(|c| c.contains(&spare)));
}

#[test]
fn a_used_up_item_is_neither_found_nor_sent_nor_saved() {
    let Used { mut b, others, gone, sent, .. } = used_up();
    let inv = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap();
    assert!(inv.containers.find(gone).is_none() && crate::loot::nested::find(&inv.containers, gone).is_none());
    assert_eq!(belts(&sent).last(), Some(&others));
    let saved: Vec<u64> = save_container(container(&b, BELT)).contents.iter().map(|i| i.uid.0).collect();
    assert_eq!(saved, others);
    let main = container(&b, MAIN).uid;
    move_item(&mut b, 1, gone, main, 20, 1);
    assert!(!listed(&b, MAIN).contains(&gone), "a client can't move it");
}

#[test]
fn it_is_removed_once() {
    let Used { mut b, others, gone, .. } = used_up();
    let player = b.player();
    remove_player_item(b.h.sim.world_mut(), player, gone);
    assert_eq!(queued(&b), 1, "Item.Remove returns on a removed item");
    let ps = [past_heartbeat(&mut b), past_heartbeat(&mut b)].concat();
    assert_eq!((queued(&b), listed(&b, BELT)), (0, others.clone()));
    assert_eq!(belts(&ps), [others], "two heartbeats, one update");
}

#[test]
fn a_split_or_a_move_that_succeeds_removes_it_at_once() {
    for amount in [4, 10] {
        let Used { mut b, others, .. } = used_up();
        let seeds = b.give_main("seed.hemp", 10);
        let main = container(&b, MAIN).uid;
        let ps = move_item(&mut b, 1, seeds, main, 20, amount);
        assert!(to_heartbeat(&b) > 0 && container(&b, MAIN).slot(20).is_some(), "moved before the heartbeat");
        assert_eq!((queued(&b), belts(&ps)), (0, vec![others]), "{amount} of 10");
    }
}

#[test]
fn a_refused_move_removes_nothing() {
    let Used { mut b, spare, .. } = used_up();
    let wear = container(&b, WEAR).uid;
    let ps = move_item(&mut b, 1, spare, wear, 0, 1);
    assert!(listed(&b, MAIN).contains(&spare) && to_heartbeat(&b) > 0);
    assert_eq!((queued(&b), belts(&ps)), (1, vec![]));
}

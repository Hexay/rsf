//! `Item.UseItem` of a stack's last piece: its place in the belt stays taken until `ItemManager.DoRemoves`.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::v3 as pv3;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::UpdateItemContainer;

use super::base_fixture::CODE_LOCK;
use super::base_harness::*;
use super::base_lock::{deploy_args, deploy_lock_packets};
use super::building::{aim, h, id_of};
use super::building_deploy::{farm_builder, slope_normal};
use super::building_fixture::HEMP;
use super::building_harness::*;
use super::harness::packets;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER, update_active_item};
use crate::item::ItemContainer;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::item::removes::{ItemRemoves, remove_player_item};
use crate::item::save::save_container;
use crate::sim::SimTime;
use crate::sim::heartbeat::Heartbeat;

const FILLER: &str = "door.hinged.wood";

fn to_heartbeat(b: &Builder) -> u128 {
    let now = b.h.sim.world().resource::<SimTime>().now;
    b.h.sim.heartbeat.next().saturating_sub(now).as_millis()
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

/// A player at a door, one place free in the belt: (the others' uids, the door).
fn at_door() -> (Builder, Vec<u64>, u64) {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    advance(&mut b, 1000); // the door's own item leaves the belt
    while listed(&b, BELT).len() < 5 {
        b.give(FILLER, 1, BELT);
    }
    let others = listed(&b, BELT);
    (b, others, id_of(&d))
}

/// The player's inventory update as a recorded run due at `at`.
fn record_run(b: &mut Builder, at: Duration) {
    let player = b.player();
    let mut inv = b.h.sim.world_mut().get_mut::<PlayerInventory>(player).unwrap();
    (inv.next_update, inv.next_run) = (Some(at.as_secs_f32()), Some(at.as_secs_f32()));
}

/// One step that reads the lock's DoDeploy: what it sends.
fn deploy_step(b: &mut Builder, held: u64, door: u64) -> Vec<Packet> {
    let m = RpcMessage { entity: held, name_id: crate::base::deployer::DO_DEPLOY, args: deploy_args(door) };
    let out = b.h.send(1, m.encode().unwrap());
    packets(&out, 1)
}

#[test]
fn one_step_runs_the_beat_then_its_packets_then_the_inventory_runs() {
    let (mut b, others, door) = at_door();
    let (_, held) = hold_item(&mut b, "lock.code");
    let both_due = |b: &mut Builder| {
        let now = b.h.now;
        b.h.sim.heartbeat = Heartbeat::first_at(now);
        record_run(b, now);
    };
    both_due(&mut b);
    let ps = deploy_step(&mut b, held, door);
    assert_eq!(queued(&b), 1, "the beat came before the packet that used the lock up");
    assert_eq!(belts(&ps), std::slice::from_ref(&others), "the run came after it");
    b.h.now += Duration::from_millis(10);
    both_due(&mut b);
    let out = b.h.step(Vec::new());
    assert_eq!(queued(&b), 0);
    assert_eq!(belts(&packets(&out, 1)), [others], "the run came after the beat");
}

#[test]
fn a_recorded_run_no_step_took_goes_before_the_next_packets() {
    let (mut b, _, door) = at_door();
    let (_, held) = hold_item(&mut b, "lock.code");
    let earlier = b.h.now - Duration::from_millis(5);
    record_run(&mut b, earlier);
    let ps = deploy_step(&mut b, held, door);
    assert_eq!((queued(&b), belts(&ps)), (1, vec![]), "the lock's use waits for the run after");
}

#[test]
fn a_recorded_run_has_a_step_of_its_own_and_leaves_the_free_frames_where_they_were() {
    let (mut b, ..) = at_door();
    b.h.step(Vec::new());
    let frame = b.h.sim.next_deadline();
    assert_eq!(frame, b.h.now + crate::sim::frame_period(b.h.sim.world()));
    let at = b.h.now + Duration::from_millis(1);
    record_run(&mut b, at);
    let step = b.h.sim.next_deadline();
    assert!(step.abs_diff(at) < Duration::from_micros(100), "{step:?} {at:?}");
    b.h.now = step;
    b.h.step(Vec::new());
    let taken = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap().next_run.is_none();
    assert_eq!((taken, b.h.sim.next_deadline()), (true, frame));
}

#[test]
fn what_falls_due_by_a_recorded_run_waits_for_the_frame_after_it() {
    let (mut b, others, _) = at_door();
    b.h.step(Vec::new());
    let (frame, clock) = (b.h.sim.next_deadline(), *b.h.sim.world().resource::<SimTime>());
    let at = b.h.now + Duration::from_millis(2);
    record_run(&mut b, at);
    let player = b.player();
    b.h.sim.world_mut().get_mut::<PlayerInventory>(player).unwrap().containers.0[BELT].dirty = true;
    b.h.now = b.h.sim.next_deadline();
    let beat = at - Duration::from_millis(1);
    b.h.sim.heartbeat = Heartbeat::first_at(beat);
    let out = b.h.step(Vec::new());
    assert_eq!(belts(&packets(&out, 1)), [others], "the run itself went");
    assert_eq!(b.h.sim.heartbeat.next(), beat, "the frame's timers were past");
    let now = *b.h.sim.world().resource::<SimTime>();
    assert_eq!((now.now, now.frame), (clock.now, clock.frame), "no frame of its own");
    assert_eq!(b.h.sim.next_deadline(), frame, "the beat waits for the next frame");
    b.h.now = frame;
    b.h.step(Vec::new());
    assert!(b.h.sim.heartbeat.next() > beat);
    assert_eq!(b.h.sim.world().resource::<SimTime>().delta, (frame - clock.now).as_secs_f32(), "with its whole deltaTime");
}

fn used_up() -> Used {
    let (mut b, others, door) = at_door();
    let spare = b.give(FILLER, 1, MAIN).0;
    while to_heartbeat(&b) < 950 {
        advance(&mut b, 10);
    }
    let (_, sent) = deploy_lock_packets(&mut b, "lock.code", CODE_LOCK, door);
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

/// accept-trade-v1's pumpkin seed: moved to the belt 0.78 s after a hemp seed was used up there, before the beat.
#[test]
fn a_seed_the_full_belt_refused_is_planted_only_after_the_heartbeat() {
    let Some(mut b) = farm_builder() else { return };
    let player = b.player();
    while listed(&b, BELT).len() < 5 {
        b.give(FILLER, 1, BELT);
    }
    let (used, held) = b.give("seed.hemp", 1, BELT);
    let (seed, seed_held) = b.give("seed.hemp", 1, MAIN);
    let belt = container(&b, BELT).uid;
    let slot = container(&b, BELT).items.iter().position(|i| i.uid == used).unwrap() as i8;
    update_active_item(b.h.sim.world_mut(), player, used);
    while to_heartbeat(&b) < 950 {
        advance(&mut b, 10);
    }
    let at = |b: &Builder, z| aim(b, HEMP, pv3(1.5, h(1.5), z), slope_normal(), 0.0);
    let m = at(&b, -0.75);
    b.place(held, &m);
    assert_eq!(b.spawned(HEMP).len(), 1);

    let m = at(&b, 0.75);
    let move_and_place = |b: &mut Builder| {
        move_item(b, 1, seed, belt, slot, 1);
        update_active_item(b.h.sim.world_mut(), player, seed);
        b.place(seed_held, &m)
    };
    let ps = move_and_place(&mut b);
    assert!(to_heartbeat(&b) > 0 && queued(&b) == 1, "still before the beat");
    assert_eq!((b.spawned(HEMP).len(), commands(&ps)), (1, vec![]), "IsActiveItem refuses without a word");

    past_heartbeat(&mut b);
    move_and_place(&mut b);
    assert_eq!(b.spawned(HEMP).len(), 2);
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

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
use crate::item::moves::{BELT, MAIN};
use crate::item::removes::ItemRemoves;
use crate::sim::SimTime;

const FILLER: &str = "door.hinged.wood";

fn to_heartbeat(b: &Builder) -> u128 {
    let now = b.h.sim.world().resource::<SimTime>().now;
    b.h.sim.housekeeping.next().saturating_sub(now).as_millis()
}

fn listed(b: &Builder, c: usize) -> Vec<u64> {
    let inv = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap();
    inv.containers.0[c].items.iter().map(|i| i.uid).collect()
}

fn belts(ps: &[Packet]) -> Vec<Vec<u64>> {
    rpcs(ps, UPDATED_ITEM_CONTAINER)
        .into_iter()
        .filter_map(|r| UpdateItemContainer::decode(&r.args, rsf_proto::Limits::NONE).ok())
        .filter(|u| u.r#type == BELT as i32)
        .map(|u| u.container[0].contents.iter().map(|i| i.uid.0).collect())
        .collect()
}

#[test]
fn a_used_up_items_place_is_taken_until_the_heartbeat() {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    while listed(&b, BELT).len() < 5 {
        b.give(FILLER, 1, BELT);
    }
    let others = listed(&b, BELT);
    let spare = b.give(FILLER, 1, MAIN).0;
    while to_heartbeat(&b) < 950 {
        advance(&mut b, 10);
    }

    let (_, ps) = deploy_lock_packets(&mut b, "lock.code", CODE_LOCK, id_of(&d));
    assert_eq!(listed(&b, BELT).len(), 6, "the used-up lock is still listed");
    assert_eq!(belts(&ps).last(), Some(&others), "but no update shows it");
    let belt = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap().containers.0[BELT].uid;
    let free = (0..6).find(|&s| b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap().containers.0[BELT].slot(s).is_none()).unwrap();

    let ps = move_item(&mut b, 1, spare, belt, free as i8, 1);
    assert!(to_heartbeat(&b) > 0 && listed(&b, MAIN).contains(&spare), "the belt is full");
    assert_eq!(belts(&ps), Vec::<Vec<u64>>::new(), "a refused move sends nothing");

    let ps = advance(&mut b, 1000);
    assert_eq!(listed(&b, BELT), others);
    assert_eq!(belts(&ps), [others.clone()], "one update when it leaves");
    assert!(b.h.sim.world().resource::<ItemRemoves>().0.is_empty());
    assert_eq!(belts(&advance(&mut b, 1500)), Vec::<Vec<u64>>::new(), "removed once");

    let ps = move_item(&mut b, 1, spare, belt, free as i8, 1);
    assert!(listed(&b, BELT).contains(&spare));
    assert!(belts(&ps).last().is_some_and(|c| c.contains(&spare)));
}

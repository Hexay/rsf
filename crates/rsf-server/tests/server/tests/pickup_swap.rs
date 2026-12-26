//! Picking up a backpack while one is worn (`PlayerInventory.WearItemCheck`'s displaced clothing).

use bevy_ecs::prelude::With;

use super::gather::Player;
use super::pickup_rules::*;
use super::pickup_timer::{PICKUP_TIMER, drop_visible};
use crate::entity::Networkable;
use crate::entity::world_item::WorldItem;
use crate::item::moves::{MAIN, WEAR};
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;

/// The held pickup of a filled backpack; its item uid.
fn pick_up_backpack(p: &mut Player) -> u64 {
    p.wait(6.0);
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    let w = p.h.sim.world_mut();
    let bag = filled_backpack(w);
    let uid = bag.uid;
    let id = drop_visible(w, bag, at);
    rpc(p, id, PICKUP_TIMER);
    p.wait(3.5);
    rpc(p, id, PICKUP);
    uid
}

fn worn(p: &Player) -> Option<u64> {
    let wear = &inv(p).containers.0[WEAR];
    wear.slot(7).map(|i| wear.items[i].uid)
}

fn on_the_ground(p: &mut Player) -> Vec<u64> {
    let w = p.h.sim.world_mut();
    w.query_filtered::<&WorldItem, With<Networkable>>().iter(w).map(|i| i.0.uid).collect()
}

/// det-gather-backpack f1185, f1350.
#[test]
fn a_picked_up_backpack_replaces_a_filled_worn_one_which_drops() {
    let mut p = with_items();
    let old = filled_backpack(p.h.sim.world_mut());
    let old_uid = old.uid;
    put(&mut p, WEAR, old, 7);
    let new = pick_up_backpack(&mut p);
    assert_eq!((worn(&p), on_the_ground(&mut p)), (Some(new), vec![old_uid]));
}

#[test]
fn an_empty_worn_backpack_goes_to_main() {
    let mut p = with_items();
    wear_backpack(&mut p);
    let old = worn(&p);
    let new = pick_up_backpack(&mut p);
    let main: Vec<_> = inv(&p).containers.0[MAIN].items.iter().map(|i| i.uid).collect();
    assert_eq!((worn(&p), main, on_the_ground(&mut p)), (Some(new), Vec::from_iter(old), vec![]));
}

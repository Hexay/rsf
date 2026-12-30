//! Sitting at and leaving a card game: the machine's mount flags, and when the chips given back are sent.

use super::card_table::{MACHINE, Poker};
use crate::base::flags::{IN_USE, RESERVED11, RESERVED17, has};
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::MAIN;

/// `UpdateMountFlags`: its seats share one prefab, and only one mount point has `isDriver`.
#[test]
fn only_the_driver_seat_sets_the_driver_flag() {
    let mut p = Poker::at(MACHINE, 0);
    let table = p.table;
    let flags = |p: &mut Poker| [IN_USE, RESERVED11, RESERVED17].map(|f| has(p.w(), table, f));
    assert_eq!(flags(&mut p), [true, true, true]);
    p.stand_up(1);
    assert_eq!(flags(&mut p), [true, false, false]);
    p.stand_up(0);
    assert_eq!(flags(&mut p), [false, false, false]);
}

/// `PrePlayerDismount` only calls `MoveToContainer`: the next `InventoryUpdate` sends the container, with its temperature.
#[test]
fn chips_given_back_on_standing_up_wait_for_the_inventory_update() {
    let mut p = Poker::at(MACHINE, 200);
    let player = p.players[0];
    let dirty = |p: &mut Poker| {
        let c = &p.w().get::<PlayerInventory>(player).unwrap().containers.0[MAIN];
        c.dirty || c.unsent
    };
    p.f.wait(1.0);
    assert!(!dirty(&mut p));
    p.stand_up(0);
    assert_eq!((p.carried(0), dirty(&mut p)), (200, true));
    p.f.wait(1.0);
    assert!(!dirty(&mut p));
}

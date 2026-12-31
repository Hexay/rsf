//! `ItemCmd` on what lies in the opened trunk.

use super::super::item_cmd_opened::{Who, is_used_and_dropped, open};
use super::{BOX_CODE, Car, Did};
use crate::loot::player_loot::LootRef;

#[test]
fn food_in_an_opened_trunk_is_eaten_and_dropped() {
    let mut c = Car::locked();
    let (trunk, store) = (c.trunk, c.store);
    assert_eq!(c.send(trunk, BOX_CODE,Some("1234")), Did::Opened(store));
    let me = Who { conn: 1, player: c.me };
    assert_eq!(open(&c.h, me), [LootRef::Inventory(store)]);
    is_used_and_dropped(&mut c.h, me, LootRef::Inventory(store));
}

//! Looting the dead player's backpack (`combat::drop_loot`): open, close with items left (the
//! removal timer restarts), close emptied (killed). `PlayerOpenLoot` direct: the fixture's bag
//! fails `IsVisible` from A's eyes.

use bevy_ecs::entity::Entity;
use rsf_net::{Payload, RpcMessage};

use super::corpse_rejoin::kill_b;
use super::damage_fixture::{A_ROCK, Fight, HELMET, JACKET, player};
use super::harness::A_ID;
use crate::combat::corpse::PlayerCorpse;
use crate::combat::drop_container::{DroppedItemContainer, removal_time};
use crate::combat::drop_loot::{player_open_loot, remove_me};
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::{Invoke, due_at};
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::loot::LootInventory;
use crate::loot::panel::{Looting, clear};
use crate::sim::SimTime;

const OPEN: i32 = 8;
const RESERVED2: i32 = 0x100;

fn backpack(f: &mut Fight) -> Entity {
    kill_b(f);
    let w = f.h.sim.world_mut();
    let corpse = w.query::<(Entity, &PlayerCorpse)>().iter(w).next().expect("a corpse").0;
    crate::entity::kill::kill(w, corpse);
    w.query::<(Entity, &DroppedItemContainer)>().iter(w).next().expect("a backpack").0
}

#[test]
fn a_looted_backpack_restarts_its_timer_and_dies_once_emptied() {
    let mut f = Fight::new();
    let bag = backpack(&mut f);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    player_open_loot(w, a, bag);
    assert_eq!(w.get::<Looting>(a).and_then(|l| l.source), Some(bag));
    assert_eq!(crate::base::flags::get(w, bag) & (OPEN | RESERVED2), OPEN | RESERVED2);

    clear(w, a);
    assert!(w.get::<DroppedItemContainer>(bag).is_some(), "items left: it stays");
    assert_eq!(crate::base::flags::get(w, bag) & OPEN, 0);
    let now = w.resource::<SimTime>().seconds();
    assert_eq!(due_at(w, bag, Invoke::DropRemoveMe), Some(now + removal_time(w, bag)));

    player_open_loot(w, a, bag);
    w.get_mut::<LootInventory>(bag).unwrap().0.items.clear();
    clear(w, a);
    assert!(w.get::<DroppedItemContainer>(bag).is_none(), "emptied: killed");
}

/// A `MoveItem` by player A; whether it was told the container takes no player items.
fn moves(f: &mut Fight, uid: u64, into: u64, slot: u8) -> bool {
    let args = [&uid.to_le_bytes()[..], &into.to_le_bytes(), &[slot], &1u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
    let out = f.h.send(1, RpcMessage { entity: A_ID, name_id: MOVE_ITEM, args }.encode().unwrap());
    super::craft_fixture::lines(&out).iter().any(|s| s.contains("error_doesntacceptplayeritems"))
}

#[test]
fn a_dropped_bag_takes_no_player_items_and_swaps_only_attire_for_what_is_worn() {
    let mut f = Fight::new();
    let bag = backpack(&mut f);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let mut made = |id: i32, at: i32| {
        let mut i = crate::item_create::create(w, id, 1).unwrap();
        i.position = at;
        (i.uid, i)
    };
    let ((helmet, h), (jacket, j)) = (made(HELMET, 0), made(JACKET, 0));
    let c = &mut w.get_mut::<LootInventory>(bag).unwrap().0;
    (c.items, c.capacity) = (vec![h], 4);
    let into = c.uid;
    let mut inv = w.get_mut::<PlayerInventory>(a).unwrap();
    inv.containers.0[2].items = vec![j];
    let [main, belt, worn] = [0, 1, 2].map(|k| inv.containers.0[k].uid);
    player_open_loot(w, a, bag);
    let at = |f: &Fight, uid: u64| {
        let w = f.h.sim.world();
        let all = w.get::<PlayerInventory>(a).unwrap().containers.0.iter().chain([&w.get::<LootInventory>(bag).unwrap().0]);
        all.into_iter().find(|c| c.find(uid).is_some()).map(|c| c.uid)
    };
    assert!(moves(&mut f, A_ROCK, into, 1), "from the player");
    assert!(moves(&mut f, helmet, into, 2), "within the bag");
    assert_eq!((at(&f, A_ROCK), at(&f, helmet)), (Some(belt), Some(into)));
    moves(&mut f, helmet, belt, 0);
    assert_eq!((at(&f, A_ROCK), at(&f, helmet)), (Some(belt), Some(into)), "no swap with the belt");
    moves(&mut f, helmet, worn, 0);
    assert_eq!((at(&f, jacket), at(&f, helmet)), (Some(into), Some(worn)), "attire for attire");
    moves(&mut f, jacket, main, 0);
    assert_eq!(at(&f, jacket), Some(main), "into a free slot");
}

#[test]
fn remove_me_waits_while_open() {
    let mut f = Fight::new();
    let bag = backpack(&mut f);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    player_open_loot(w, a, bag);
    remove_me(w, bag);
    assert!(w.get::<DroppedItemContainer>(bag).is_some());
    assert!(due_at(w, bag, Invoke::DropRemoveMe).is_some());
    clear(w, a);
    remove_me(w, bag);
    assert!(w.get::<DroppedItemContainer>(bag).is_none());
}

//! Looting the dead player's backpack (`combat::drop_loot`): open, close with items left (the
//! removal timer restarts), close emptied (killed). `PlayerOpenLoot` direct: the fixture's bag
//! fails `IsVisible` from A's eyes.

use bevy_ecs::entity::Entity;

use super::corpse_rejoin::kill_b;
use super::damage_fixture::{Fight, player};
use crate::combat::corpse::PlayerCorpse;
use crate::combat::drop_container::{DroppedItemContainer, removal_time};
use crate::combat::drop_loot::{player_open_loot, remove_me};
use crate::entity::invoke::{Invoke, due_at};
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

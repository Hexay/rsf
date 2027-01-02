//! A worn item that leaves (or reaches) a player other than by MoveItem: who stands beside them gets the worn
//! items at once (`PlayerInventory.OnClothingChanged`), no InventoryUpdate needed.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::Packet;

use super::car_lift_car::{LOCKER, METAL, content, id, spawn};
use super::damage_fixture::{Fight, HELMET, JACKET, player};
use super::harness::packets;
use super::inventory::updates;
use crate::console_args::Args;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::moves::{MAIN, WEAR};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::net::NetCommand;

/// B beside A, who wears a jacket; no InventoryUpdate of either is due.
struct Scene {
    f: Fight,
    a: Entity,
    b: Entity,
    jacket: u64,
}

impl Scene {
    fn new() -> Self {
        let mut f = Fight::with(content());
        let (a, b) = (player(&f.h, 1), player(&f.h, 2));
        let w = f.h.sim.world_mut();
        let item = crate::item_create::create(w, JACKET, 1).unwrap();
        let jacket = item.uid;
        w.get_mut::<PlayerInventory>(a).unwrap().containers.0[WEAR].insert(item).unwrap();
        f.wait(1.5);
        let mut s = Self { f, a, b, jacket };
        s.stop_updates();
        s
    }

    fn stop_updates(&mut self) {
        for p in [self.a, self.b] {
            self.w().get_mut::<PlayerInventory>(p).unwrap().next_update = Some(f32::MAX);
        }
    }

    fn w(&mut self) -> &mut World {
        self.f.h.sim.world_mut()
    }

    fn worn(&mut self) -> Vec<i32> {
        let a = self.a;
        self.w().get::<PlayerInventory>(a).unwrap().containers.0[WEAR].items.iter().map(|i| i.itemid).collect()
    }

    /// How many of A's containers B is sent in the frames after `act`.
    fn seen(&mut self, act: impl FnOnce(&mut World)) -> usize {
        self.f.h.advance(Duration::from_millis(5));
        act(self.w());
        let out: Vec<NetCommand> = self.f.h.advance(Duration::from_millis(40));
        let a = self.a;
        let of = id(self.w(), a);
        packets(&out, 2).iter().filter(|p| matches!(p, Packet::RpcMessage(m) if m.entity == of && m.name_id == UPDATED_ITEM_CONTAINER)).count()
    }

    fn locker(&mut self) -> Entity {
        let at = self.f.a_pos;
        spawn(self.w(), LOCKER, Vec3::new(at.x, at.y, at.z + 1.0), None)
    }
}

/// The control: nothing of A is sent when only its main inventory changes.
#[test]
fn a_change_of_the_main_inventory_is_not_shown_to_the_other_player() {
    let mut s = Scene::new();
    let a = s.a;
    assert_eq!(s.seen(|w| w.get_mut::<PlayerInventory>(a).unwrap().containers.0[MAIN].dirty = true), 0);
}

#[test]
fn a_used_up_worn_item_is_gone_for_the_other_player() {
    let mut s = Scene::new();
    let (a, jacket) = (s.a, s.jacket);
    let sent = s.seen(|w| {
        crate::item::removes::remove_player_item(w, a, jacket);
        crate::item::removes::do_removes(w);
    });
    assert_eq!((sent, s.worn()), (1, vec![]));
}

#[test]
fn a_lockers_swap_shows_the_other_player_the_new_clothes() {
    let mut s = Scene::new();
    let (a, locker) = (s.a, s.locker());
    let mut helmet = crate::item_create::create(s.w(), HELMET, 1).unwrap();
    helmet.position = 0;
    s.w().get_mut::<LootInventory>(locker).unwrap().0.insert(helmet).unwrap();
    let sent = s.seen(|w| crate::base::locker::rpc_equip(w, a, locker, &0i32.to_le_bytes()).unwrap());
    assert_eq!(s.worn(), [HELMET]);
    assert!(sent > 0);
}

#[test]
fn a_cleared_inventory_undresses_the_player_for_the_other() {
    for args in ["", "--wear"] {
        let mut s = Scene::new();
        let a = s.a;
        let sent = s.seen(|w| drop(crate::conn::clear_inventory::run(w, a, &Args::parse(args))));
        assert!(s.worn().is_empty() && sent > 0, "{args:?}: {sent}");
    }
}

#[test]
fn a_worn_item_moved_into_a_machine_is_gone_for_the_other_player() {
    let mut s = Scene::new();
    let (a, machine) = (s.a, s.locker());
    let sent = s.seen(|w| crate::deployable::display::vending_items::move_items_into_container(w, a, JACKET, 1, machine));
    assert_eq!((sent, s.worn()), (1, vec![]));
}

/// `SendUpdatedInventory`: the main inventory is its owner's alone, the belt is everyone's (`antihack.hotbar_network_mode` 0),
/// the worn items go out without what is in them. A sleeper has no owner to send to.
#[test]
fn the_others_get_neither_the_main_inventory_nor_what_is_in_a_worn_item() {
    for asleep in [false, true] {
        let mut s = Scene::new();
        let (a, jacket) = (s.a, s.jacket);
        let inside = crate::item_create::create(s.w(), METAL, 3).unwrap();
        let mut inv = s.w().get_mut::<PlayerInventory>(a).unwrap();
        let i = inv.containers.0[WEAR].find(jacket).unwrap();
        let mut pocket = ItemContainer::server_initialize(0, 4, 0, 0, Accept::Any);
        pocket.insert(inside).unwrap();
        inv.containers.0[WEAR].items[i].contents = Some(Box::new(pocket));
        if asleep {
            s.f.h.disconnect(1);
            s.stop_updates();
        }
        s.f.h.advance(Duration::from_millis(5));
        for c in &mut s.w().get_mut::<PlayerInventory>(a).unwrap().containers.0 {
            c.dirty = true;
        }
        crate::entity::player_inv_events::on_clothing_changed(s.w(), a);
        let out = s.f.h.advance(Duration::from_millis(40));
        let pockets = |conn| -> Vec<(i32, bool)> {
            let full = |c: &rsf_proto::generated::protobuf::ItemContainer| c.contents.iter().any(|i| i.contents.is_some());
            updates(&out, conn).iter().map(|u| (u.r#type, u.container.iter().any(full))).collect()
        };
        assert_eq!(pockets(2), [(1, false), (2, false)], "asleep {asleep}");
        assert_eq!(pockets(1), if asleep { vec![] } else { vec![(0, false), (1, false), (2, true)] });
    }
}

/// A sleeps, looted by B: what B is sent of A's containers after `act` on the jacket.
fn looted(act: impl FnOnce(&mut World, [Entity; 2], u64)) -> usize {
    let mut s = Scene::new();
    let (a, b, jacket) = (s.a, s.b, s.jacket);
    s.f.h.disconnect(1);
    s.stop_updates();
    assert!(crate::persist::sleeper_loot::rpc_loot_player(s.w(), b, a));
    let sent = s.seen(|w| act(w, [a, b], jacket));
    assert!(s.worn().is_empty());
    sent
}

/// A sleeper has no connection: its worn items still go to everyone near it.
#[test]
fn what_is_taken_off_a_sleeper_is_gone_for_who_stands_there() {
    let sent = looted(|w, [a, b], jacket| assert!(crate::persist::sleeper_loot::move_from(w, b, a, jacket, 0, -1, 1)));
    assert!(sent > 0);
}

#[test]
fn what_is_dropped_out_of_a_sleeper_is_gone_for_who_stands_there() {
    let sent = looted(|w, [_, b], jacket| {
        let at = crate::entity::bounds::eyes_position(w, b);
        crate::loot::drop::drop_out(w, b, jacket, 1, Vec3::new(at.x, at.y, at.z), rsf_physics::Vec3::ZERO);
    });
    assert!(sent > 0);
}

//! Fitted mods at work: after a restart (what both players are sent, silencer, light and sight), the
//! magazine they resize, moves out of an open box into one's own gun, and MoveItem's refusals.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;

use super::damage_fixture::player;
use super::gun_mods::{AMMO, GUN, LASER, LIGHT, SCOPE, SILENCER, content, harness, move_item};
use super::harness::*;
use super::metabolism_fixture::give;
use super::persist::restart;
use crate::base::flags::{ON, TRANSFERRING};
use crate::entity::held::Held;
use crate::entity::inventory::{PlayerInventory, update_active_item};
use crate::entity::player_flags::pf;
use crate::entity::{NetId, NetIndex};
use crate::guns::attachments;
use crate::guns::magazine::{Magazine, set_ammo_count};
use crate::item::container::Accept;
use crate::item::moves::{Containers, MAIN};
use crate::item::{Item, ItemContainer};
use crate::loot::panel::Looting;
use crate::loot::{LootInventory, nested};
use crate::math::Vec3;
use crate::net::NetCommand;

const STEP: Duration = Duration::from_millis(300);

fn at(h: &Harness, id: u64) -> Entity {
    h.sim.world().resource::<NetIndex>().0[&NetId(id)]
}

fn cs(h: &Harness) -> &Containers {
    &h.sim.world().get::<PlayerInventory>(player(h, 1)).unwrap().containers
}

fn contents(h: &Harness, gun: u64) -> u64 {
    cs(h).item(gun).unwrap().contents.as_ref().unwrap().uid
}

/// (parent, bone, flags) `conn` was last sent for the entity.
fn sent(out: &[NetCommand], conn: u64, id: u64) -> Option<(u64, u32, i32)> {
    let of = |p| match p {
        Packet::Entities(e) if e.entity.base_networkable.as_ref()?.uid.0 == id => {
            let p = e.entity.parent.as_ref().map_or((0, 0), |p| (p.uid.0, p.bone));
            Some((p.0, p.1, e.entity.base_entity.as_ref()?.flags))
        }
        _ => None,
    };
    packets(out, conn).into_iter().filter_map(of).next_back()
}

fn hold(h: &mut Harness, gun: u64) -> Vec<NetCommand> {
    let me = player(h, 1);
    update_active_item(h.sim.world_mut(), me, gun);
    h.advance(STEP)
}

#[test]
fn a_fitted_mod_keeps_working_and_showing_after_a_restart() {
    let mut h = harness();
    let (gun, gun_id) = give(&mut h, 1, GUN, 1);
    let [light, silencer] = [LIGHT, SILENCER].map(|id| give(&mut h, 1, id, 1));
    let mods = contents(&h, gun);
    for uid in [light.0, silencer.0] {
        move_item(&mut h, uid, mods, -1);
    }
    let before = hold(&mut h, gun);
    let shown = [1, 2].map(|c| [light.1, silencer.1].map(|m| sent(&before, c, m)));
    assert!(shown[1][0].is_some_and(|s| s.0 == gun_id), "{shown:?}");

    let mut h = restart(h.sim.world(), content());
    for (id, on) in [(light.1, gun_id), (silencer.1, gun_id)] {
        assert_eq!(h.sim.world().get::<Held>(at(&h, id)).unwrap().owner, Some(NetId(on)));
    }
    let e = at(&h, gun_id);
    assert_eq!(crate::entity::held_children::of(h.sim.world(), e), [at(&h, light.1), at(&h, silencer.1)], "in load order");
    let mut out = h.join(1, 7);
    out.extend(h.join(2, 8));
    out.extend(h.wake(1, Vec3::ZERO).1);
    out.extend(h.wake(2, Vec3::new(1.0, 0.0, 0.0)).1);
    out.extend(h.advance(STEP));
    for m in [light.1, silencer.1] {
        assert_eq!(sent(&out, 2, m), None, "on a holstered gun it is not another player's to see");
    }
    let out = hold(&mut h, gun);
    assert_eq!([1, 2].map(|c| [light.1, silencer.1].map(|m| sent(&out, c, m))), shown, "as before the restart");

    let w = h.sim.world_mut();
    assert!(attachments::is_silenced(w, e));
    crate::npc::weapon::set_lights_on(w, e, true);
    let out = h.advance(STEP);
    for conn in [1, 2] {
        let was = shown[conn as usize - 1][0].unwrap();
        assert_eq!(sent(&out, conn, light.1), Some((was.0, was.1, was.2 | ON)), "conn {conn}: the light is on");
    }
    let me = player(&h, 1);
    update_active_item(h.sim.world_mut(), me, 0);
    let out = h.advance(STEP);
    let gone = |conn, id| packets(&out, conn).iter().any(|p| matches!(p, Packet::EntityDestroy(d) if d.id == id));
    assert!(gone(2, gun_id) && gone(2, light.1) && gone(2, silencer.1), "holstered: gone with the gun");
}

#[test]
fn a_loaded_sight_narrows_the_aim_cone() {
    let mut h = harness();
    let (gun, gun_id) = give(&mut h, 1, GUN, 1);
    let scope = give(&mut h, 1, SCOPE, 1).0;
    let mods = contents(&h, gun);
    move_item(&mut h, scope, mods, -1);
    let mut h = restart(h.sim.world(), content());
    let e = at(&h, gun_id);
    assert_eq!(attachments::sight_aim_cone(h.sim.world_mut(), e), (0.25, 0.0));
}

fn magazine(h: &Harness, id: u64) -> (i32, i32) {
    let m = h.sim.world().get::<Magazine>(at(h, id)).unwrap();
    (m.capacity, m.contents)
}

fn rounds(h: &Harness) -> Vec<i32> {
    cs(h).0[MAIN].items.iter().filter(|i| i.itemid == AMMO).map(|i| i.amount).collect()
}

#[test]
fn an_extended_magazine_holds_more_and_empties_when_it_comes_off() {
    let mut h = harness();
    let (gun, id) = give(&mut h, 1, GUN, 1);
    h.advance(STEP);
    let laser = give(&mut h, 1, LASER, 1).0;
    let mods = contents(&h, gun);
    move_item(&mut h, laser, mods, -1);
    assert_eq!(magazine(&h, id), (38, 0));
    let e = at(&h, id);
    set_ammo_count(h.sim.world_mut(), e, 30);
    let main = cs(&h).0[MAIN].uid;
    move_item(&mut h, laser, main, -1);
    assert_eq!((magazine(&h, id), rounds(&h)), ((30, 30), vec![]), "what fits stays");

    move_item(&mut h, laser, mods, -1);
    set_ammo_count(h.sim.world_mut(), e, 38);
    move_item(&mut h, laser, main, -1);
    assert_eq!((magazine(&h, id), rounds(&h)), ((30, 0), vec![38]));
}

#[test]
fn a_gun_saved_with_or_without_a_magazine_still_resizes_after_a_restart() {
    let mut h = harness();
    let guns = [(); 2].map(|()| give(&mut h, 1, GUN, 1));
    let laser = give(&mut h, 1, LASER, 1).0;
    h.advance(STEP);
    let full = contents(&h, guns[0].0);
    move_item(&mut h, laser, full, -1);

    let mut h = restart(h.sim.world(), content());
    h.join(1, 7);
    h.wake(1, Vec3::ZERO);
    h.advance(STEP);
    let capacities = |h: &Harness| guns.map(|(_, id)| magazine(h, id).0);
    assert_eq!(capacities(&h), [38, 30]);
    let main = cs(&h).0[MAIN].uid;
    move_item(&mut h, laser, main, -1);
    assert_eq!(capacities(&h), [30, 30]);
    let empty = contents(&h, guns[1].0);
    move_item(&mut h, laser, empty, -1);
    assert_eq!(capacities(&h), [30, 38], "one that was empty in the save");
}

/// `items` in a box that conn 1 looks into, standing where conn 2's player does (its entity carries it): the box, its container and the uids.
fn open_box(h: &mut Harness, items: &[i32]) -> (Entity, u64, Vec<u64>) {
    let (me, src) = (player(h, 1), player(h, 2));
    let w = h.sim.world_mut();
    let uid = w.resource_mut::<crate::entity::NetIds>().take().0;
    let mut c = ItemContainer::server_initialize(uid, 6, 0, 0, Accept::Any);
    let made: Vec<Item> = items.iter().map(|&i| crate::item_create::create(w, i, 1).unwrap()).collect();
    let uids = made.iter().map(|i| i.uid).collect();
    made.into_iter().for_each(|i| c.insert(i).unwrap());
    w.entity_mut(src).insert(LootInventory(c));
    w.entity_mut(me).insert(Looting { source: Some(src), send_at: None, containers: vec![crate::loot::player_loot::LootRef::Inventory(src)] });
    (src, uid, uids)
}

#[test]
fn a_gun_is_unloaded_inside_an_open_box() {
    let mut h = harness();
    let (src, _, uids) = open_box(&mut h, &[GUN]);
    let gun = h.sim.world().get::<LootInventory>(src).unwrap().0.items[0].held_entity;
    let e = at(&h, gun);
    set_ammo_count(h.sim.world_mut(), e, 7);
    super::item_menu::send_cmd(&mut h, uids[0], "unload_ammo");
    assert_eq!((magazine(&h, gun).1, rounds(&h)), (0, vec![7]));
}

#[test]
fn a_gun_split_off_at_a_containers_stack_limit_has_its_own_entity() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let mut c = ItemContainer::server_initialize(1, 6, 0, 0, Accept::Any);
    c.max_stack_size = 1;
    let gun = crate::item_create::create(w, GUN, 2).unwrap();
    let whole = gun.held_entity;
    assert!(crate::loot::move_to(w, &mut c, gun).is_none());
    assert_eq!(c.items[0].amount, 1);
    assert!(c.items[0].held_entity != 0 && c.items[0].held_entity != whole);
}

fn boxed(h: &Harness, src: Entity) -> Vec<(u64, i32)> {
    h.sim.world().get::<LootInventory>(src).unwrap().0.items.iter().map(|i| (i.uid, i.position)).collect()
}

fn toasted(out: &[NetCommand], phrase: &str) -> bool {
    packets(out, 1).iter().any(|p| format!("{p:?}").contains(phrase))
}

#[test]
fn a_mod_goes_from_the_open_box_straight_into_the_gun() {
    let mut h = harness();
    let (gun, id) = give(&mut h, 1, GUN, 1);
    h.advance(STEP);
    let mods = contents(&h, gun);
    let (src, root, uids) = open_box(&mut h, &[LASER, LIGHT]);

    move_item(&mut h, uids[0], root, 4);
    assert_eq!(boxed(&h, src), [(uids[0], 4), (uids[1], 1)], "a move within the box");

    move_item(&mut h, uids[0], mods, -1);
    assert_eq!(boxed(&h, src), [(uids[1], 1)]);
    let laser = nested::item(cs(&h), uids[0]).unwrap().held_entity;
    assert_eq!(nested::parent(cs(&h), uids[0]).unwrap().uid, mods);
    assert_eq!(h.sim.world().get::<Held>(at(&h, laser)).unwrap().owner, Some(NetId(id)));
    assert_eq!(magazine(&h, id), (38, 0));

    let out = move_item(&mut h, uids[1], 999_999_999, -1);
    assert!(toasted(&out, "error_invalidcontainer"));
    assert_eq!(boxed(&h, src), [(uids[1], 1)], "an unknown container takes nothing");
}

#[test]
fn a_player_in_transfer_or_in_handcuffs_moves_nothing() {
    let mut h = harness();
    let (light, _) = give(&mut h, 1, LIGHT, 1);
    let main = cs(&h).0[MAIN].uid;
    let (src, _, uids) = open_box(&mut h, &[LASER]);
    let slot = |h: &Harness| cs(h).item(light).unwrap().position;
    let me = player(&h, 1);

    let was = slot(&h);
    crate::entity::sash::set_player_flag(h.sim.world_mut(), me, pf::IS_RESTRAINED, true);
    move_item(&mut h, light, main, 9);
    assert_eq!(slot(&h), was, "restrained");
    crate::entity::sash::set_player_flag(h.sim.world_mut(), me, pf::IS_RESTRAINED, false);
    crate::entity::flags_port::set_flag_local(h.sim.world_mut(), me, TRANSFERRING, true, false);
    move_item(&mut h, light, main, 9);
    move_item(&mut h, uids[0], main, 10);
    assert_eq!((slot(&h), boxed(&h, src).len()), (was, 1), "in transfer");
    crate::entity::flags_port::set_flag_local(h.sim.world_mut(), me, TRANSFERRING, false, false);

    move_item(&mut h, light, main, 9);
    move_item(&mut h, uids[0], main, 10);
    assert_eq!((slot(&h), boxed(&h, src).len()), (9, 0), "free again");
}

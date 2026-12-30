//! `ItemCmd` "drop" of an item in an opened sleeper, corpse or horse, and what refuses it.

use bevy_ecs::prelude::{Entity, World};
use rsf_net::{Payload, RpcMessage};

use super::corpse_rejoin::kill_b;
use super::damage_fixture::{Fight, player};
use super::harness::*;
use super::item_menu::{SCRAP, cmd, count, me, send_cmd};
use crate::combat::corpse::PlayerCorpse;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player as Body;
use crate::entity::player_flags::pf;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex};
use crate::gather::give::create;
use crate::item::container::Accept;
use crate::item::container_flags::IS_LOCKED;
use crate::item::moves::{MAIN, WEAR};
use crate::item::{Item, ItemContainer};
use crate::loot::panel::Looting;
use crate::loot::player_loot::{LootRef, container, with_mut};
use crate::vehicle::horse_inventory::HorseInventories;

fn open(w: &mut World, looter: Entity, r: LootRef) {
    w.entity_mut(looter).insert(Looting { source: Some(r.holder()), send_at: None, containers: vec![r] });
}

fn dropped(w: &mut World, itemid: i32) -> Vec<i32> {
    w.query::<&WorldItem>().iter(w).filter(|i| i.0.itemid == itemid).map(|i| i.0.amount).collect()
}

fn held_in(w: &World, r: LootRef) -> Vec<(i32, i32)> {
    container(w, r).unwrap().items.iter().map(|i| (i.itemid, i.amount)).collect()
}

fn drop_part(h: &mut Harness, uid: u64, n: i32) {
    let args = [&uid.to_le_bytes()[..], &4u32.to_le_bytes(), b"drop", &n.to_le_bytes(), &0f32.to_le_bytes()].concat();
    h.send(1, RpcMessage { entity: A_ID, name_id: ITEM_CMD, args }.encode().unwrap());
}

/// Player 1 beside player 2's sleeper, whose container `of` it has open with ten scrap in it.
fn beside(of: impl FnOnce(&mut World, Entity) -> LootRef) -> (super::gather::Player, LootRef, u64) {
    let mut p = super::gather::player();
    p.h.join(2, 8);
    p.h.wake(2, crate::math::Vec3::new(p.pos.x + 1.0, p.pos.y, p.pos.z));
    p.h.disconnect(2);
    let me = me(&p);
    let w = p.h.sim.world_mut();
    let src = w.resource::<NetIndex>().0[&NetId(B_ID)];
    let r = of(w, src);
    let item = Item { position: 3, ..create(w, SCRAP, 10).unwrap() };
    let uid = item.uid;
    with_mut(w, r, |c| c.insert(item)).unwrap().unwrap();
    open(w, me, r);
    (p, r, uid)
}

fn drops_a_part_then_the_rest(of: impl FnOnce(&mut World, Entity) -> LootRef) {
    let (mut p, r, uid) = beside(of);
    let before = held_in(p.h.sim.world(), r).len();
    drop_part(&mut p.h, uid, 4);
    let me = me(&p);
    let w = p.h.sim.world_mut();
    assert!(held_in(w, r).contains(&(SCRAP, 6)));
    assert_eq!(dropped(w, SCRAP), [4]);
    assert!(w.get::<Looting>(me).unwrap().send_at.is_some(), "the panel is due its update");
    cmd(&mut p, uid, "drop");
    let w = p.h.sim.world_mut();
    assert_eq!(held_in(w, r).len(), before - 1);
    let mut all = dropped(w, SCRAP);
    all.sort_unstable();
    assert_eq!(all, [4, 6]);
}

#[test]
fn an_item_is_dropped_out_of_an_opened_player() {
    drops_a_part_then_the_rest(|_, e| LootRef::Player(e, MAIN));
}

#[test]
fn an_item_is_dropped_out_of_an_opened_horse() {
    drops_a_part_then_the_rest(|w, e| {
        let bag = || ItemContainer::server_initialize(0, 6, 0, 0, Accept::Any);
        w.entity_mut(e).insert(HorseInventories(bag(), bag()));
        // not its storage: a horse without saddle bags has no slots there and spills it
        LootRef::Horse(e, false)
    });
}

#[test]
fn an_item_is_dropped_out_of_an_opened_corpse() {
    let mut f = Fight::new();
    kill_b(&mut f);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let corpse = w.query::<(Entity, &PlayerCorpse)>().iter(w).next().map(|(e, _)| e).unwrap();
    let count = w.get::<PlayerCorpse>(corpse).unwrap().containers.len();
    let (r, item) = (0..count)
        .map(|i| LootRef::Corpse(corpse, i))
        .find_map(|r| Some((r, container(w, r)?.items.first()?.clone())))
        .expect("something in the corpse");
    open(w, a, r);
    send_cmd(&mut f.h, item.uid, "drop");
    let w = f.h.sim.world_mut();
    assert!(container(w, r).unwrap().find(item.uid).is_none());
    assert_eq!(dropped(w, item.itemid), [item.amount]);
}

#[test]
fn a_locked_container_or_a_restrained_player_drops_nothing() {
    let (mut p, r, uid) = beside(|_, e| LootRef::Player(e, WEAR));
    with_mut(p.h.sim.world_mut(), r, |c| c.flags |= IS_LOCKED);
    cmd(&mut p, uid, "drop");
    assert_eq!(dropped(p.h.sim.world_mut(), SCRAP), [0i32; 0]);

    let me = me(&p);
    let w = p.h.sim.world_mut();
    let own = Item { position: 5, ..create(w, SCRAP, 3).unwrap() };
    let own_uid = own.uid;
    w.get_mut::<PlayerInventory>(me).unwrap().containers.0[MAIN].insert(own).unwrap();
    w.get_mut::<Body>(me).unwrap().flags |= pf::IS_RESTRAINED;
    cmd(&mut p, own_uid, "drop");
    assert_eq!(count(&p, SCRAP), 3, "handcuffed: nothing of their own either");
}

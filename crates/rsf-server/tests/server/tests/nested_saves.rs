//! Containers inside a player's items through a server restart: a gun's mods, a worn backpack, armour
//! inserts. ItemContainer.Load inserts what was saved without asking CanAcceptItem.

use std::time::Duration;

use rsf_net::Packet;

use super::damage_fixture::player;
use super::gun_mods::{GUN, LIGHT, PACK, PLAIN, SCOPE, VEST, content, harness, move_item};
use super::harness::*;
use super::metabolism_fixture::give;
use super::persist::restart;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::container::{Accept, BACKPACK_SLOT};
use crate::item::moves::{Containers, WEAR};
use crate::item::save::{load_container, save_container};
use crate::item::{Item, ItemContainer};
use crate::loot::nested;
use crate::truth::ItemDefinitions;

/// An item inside another: its container's uid, then its uid, id, amount, slot and condition.
type Inside = (u64, u64, i32, i32, i32, Option<(f32, f32)>);
type Rule<'a> = (&'a str, &'a dyn Fn(&mut ItemContainer));

fn insides(cs: &Containers) -> Vec<Inside> {
    let contents = cs.0.iter().flat_map(|c| &c.items).filter_map(|i| i.contents.as_deref());
    contents.flat_map(|c| c.items.iter().map(|i| (c.uid, i.uid, i.itemid, i.amount, i.position, i.condition))).collect()
}

fn containers(h: &Harness, id: u64) -> &Containers {
    let w = h.sim.world();
    &w.get::<PlayerInventory>(w.resource::<NetIndex>().0[&NetId(id)]).unwrap().containers
}

/// A new `id` holding `inside`, worn in `slot`.
fn wear(h: &mut Harness, id: i32, slot: i32, inside: i32) {
    let me = player(h, 1);
    let w = h.sim.world_mut();
    let mut worn = crate::item_create::create(w, id, 1).unwrap();
    let within = crate::item_create::create(w, inside, 1).unwrap();
    let uid = w.resource_mut::<crate::entity::NetIds>().take().0;
    let contents = worn.contents.get_or_insert_with(|| Box::new(ItemContainer::server_initialize(uid, 2, 0, 0, Accept::Any)));
    contents.insert(within).unwrap();
    worn.position = slot;
    w.get_mut::<PlayerInventory>(me).unwrap().containers.0[WEAR].insert(worn).unwrap();
}

#[test]
fn mods_backpacks_and_inserts_survive_a_restart_and_the_next_join() {
    let mut h = harness();
    let me = h.sim.world().get::<Networkable>(player(&h, 1)).unwrap().id.0;
    let [gun, light, scope] = [GUN, LIGHT, SCOPE].map(|id| give(&mut h, 1, id, 1).0);
    let mods = containers(&h, me).item(gun).unwrap().contents.as_ref().unwrap().uid;
    for uid in [light, scope] {
        move_item(&mut h, uid, mods, -1);
    }
    // worn out in the gun: CanAcceptItem would refuse it now
    let e = player(&h, 1);
    let mut inv = h.sim.world_mut().get_mut::<PlayerInventory>(e).unwrap();
    nested::item_mut(&mut inv.containers, scope).unwrap().condition = Some((0.0, 100.0));
    wear(&mut h, PACK, BACKPACK_SLOT, PLAIN);
    wear(&mut h, VEST, 0, PLAIN);
    let before = insides(containers(&h, me));
    assert_eq!(before.len(), 4, "{before:?}");

    let mut h2 = restart(h.sim.world(), content());
    assert_eq!(insides(containers(&h2, me)), before);
    h2.join(1, 7);
    h2.wake(1, crate::math::Vec3::ZERO);
    let out = h2.advance(Duration::from_millis(300));
    assert_eq!(insides(containers(&h2, me)), before);
    assert!(!packets(&out, 1).iter().any(|p| matches!(p, Packet::EntityDestroy(_))));
}

/// Each rule a container can refuse by, on contents already in it.
#[test]
fn loading_never_asks_what_a_container_accepts() {
    let h = harness();
    let defs = h.sim.world().resource::<ItemDefinitions>();
    let holding = |change: &dyn Fn(&mut ItemContainer)| {
        let mut c = ItemContainer::server_initialize(1, 2, 0, 0, Accept::Any);
        let mut plain = Item::new(2, defs.get(PLAIN).unwrap(), 1, 0);
        plain.position = 1;
        c.items.push(plain);
        change(&mut c);
        c
    };
    let kinds: [Rule; 5] = [
        ("attachment slots", &|c| c.available_slots = vec![1]),
        ("a fish trap's or bag's allowed items", &|c| c.allowed_items = vec![SCOPE]),
        ("a bottle's contents type", &|c| c.allowed_contents = 2),
        ("the owner's callback", &|c| c.accept = Accept::Crafter),
        ("a locked container", &|c| c.flags |= crate::item::container_flags::IS_LOCKED),
    ];
    for (name, change) in kinds {
        let c = holding(change);
        let loaded = load_container(&save_container(&c), defs, c.accept);
        assert_eq!(loaded.items, c.items, "{name}");
        assert_eq!(save_container(&loaded), save_container(&c), "{name}");
        let taken = !c.is_locked() && c.can_accept_item(defs, &c.items[0], 1);
        assert!(!taken, "{name}: a move would be refused");
    }
}

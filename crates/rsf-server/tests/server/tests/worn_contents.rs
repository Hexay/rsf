//! What is inside a worn item (a backpack): its wearer's snapshots and the disk have it, nobody else's do.

use bevy_ecs::prelude::Entity;

use super::damage_fixture::player;
use super::gun_mods::{PACK, PLAIN, harness};
use super::harness::*;
use super::saved::{entities, uid};
use crate::entity::inventory::PlayerInventory;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetworkDirty, Networkable};
use crate::item::moves::WEAR;
use crate::item_create::create;

/// Player 1 wears a backpack with one item in it.
fn packed() -> (Harness, Entity) {
    let mut h = harness();
    let me = player(&h, 1);
    let w = h.sim.world_mut();
    let mut pack = create(w, PACK, 1).unwrap();
    pack.position = crate::item::container::BACKPACK_SLOT;
    let mut inside = create(w, PLAIN, 1).unwrap();
    inside.position = 0;
    pack.contents.as_mut().unwrap().insert(inside).unwrap();
    w.get_mut::<PlayerInventory>(me).unwrap().containers.0[WEAR].insert(pack).unwrap();
    (h, me)
}

/// The item ids in each worn item, `None` for one without contents.
fn worn(m: &rsf_proto::generated::protobuf::Entity) -> Vec<Option<Vec<i32>>> {
    let wear = m.base_player.as_ref().unwrap().inventory.as_ref().unwrap().inv_wear.as_ref().unwrap();
    wear.contents.iter().map(|i| i.contents.as_ref().map(|c| c.contents.iter().map(|i| i.itemid).collect())).collect()
}

#[test]
fn only_the_wearer_and_the_disk_get_what_is_in_a_worn_backpack() {
    let (mut h, me) = packed();
    let id = h.sim.world().get::<Networkable>(me).unwrap().id.0;
    h.sim.world_mut().entity_mut(me).insert(NetworkDirty);
    let out = h.advance_updates();
    let last = |conn| entities(&packets(&out, conn)).iter().rev().find(|m| uid(m) == id).map(worn);
    assert_eq!(last(1), Some(vec![Some(vec![PLAIN])]), "the wearer");
    assert_eq!(last(2), Some(vec![None]), "somebody beside");
    let disk = save(h.sim.world(), me, SaveInfo::disk(1.0, 1)).unwrap();
    assert_eq!(worn(&disk), [Some(vec![PLAIN])], "the disk");
}

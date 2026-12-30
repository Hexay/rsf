//! `PlayerInventory.UpdateAccessoryOnItem` through the client's RPC: a gun's charm.

use serde_json::json;

use super::damage_fixture::{Fight, player};
use super::held_tools::{CHARGE, call, content_and_items, holding_in};
use super::metabolism_fixture::give;
use crate::combat::wounded::WOUNDED;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::save::{load_item, save_item};
use crate::truth::ItemDefinitions;

const GUN: i32 = 9102;
const CHARM: u64 = 130_091;
const UPDATE: &str = "PlayerInventory.UpdateAccessoryOnItem";

fn gun() -> (Fight, u64, u64) {
    let path = "assets/test/charmed.entity.prefab";
    let item = json!({"itemid": GUN, "shortname": "charmed", "stackable": 1, "flags": "0", "itemType": "Generic",
        "category": "Weapon", "supportsAccessories": true,
        "components": [{"$type": "ItemModEntity", "entityPrefab": path, "playerOnlyEntity": false}]});
    let content = content_and_items(
        |entities, _| {
            entities.push(json!({"prefabID": 0x7716_0001, "path": path, "type": "AttackEntity",
                "typeChain": ["AttackEntity", "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop"}}));
        },
        vec![item],
    );
    let (mut f, uid, held) = holding_in(content, GUN);
    charm(&mut f, uid, held);
    (f, uid, held)
}

/// As a save with a charm on the item leaves both.
fn charm(f: &mut Fight, uid: u64, held: u64) {
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    for i in w.get_mut::<PlayerInventory>(a).unwrap().containers.0.iter_mut().flat_map(|c| &mut c.items).filter(|i| i.uid == uid) {
        i.set_attachment(CHARM);
    }
    let e = w.resource::<NetIndex>().0[&NetId(held)];
    let mut saved = w.get::<Restored>(e).map(|r| r.0.clone()).unwrap_or_default();
    saved.base_entity.get_or_insert_with(Default::default).attachment_id = CHARM;
    w.entity_mut(e).insert(Restored(saved));
}

/// The charm on the item and on its entity.
fn charms(f: &Fight, uid: u64, held: u64) -> (u64, u64) {
    let w = f.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(held)];
    let on_entity = w.get::<Restored>(e).and_then(|r| r.0.base_entity.as_deref()).map_or(0, |b| b.attachment_id);
    (w.get::<PlayerInventory>(player(&f.h, 1)).unwrap().containers.item(uid).unwrap().attachment(), on_entity)
}

fn update(f: &mut Fight, uid: u64, accessory: i32) {
    let me = f.h.sim.world().get::<Networkable>(player(&f.h, 1)).unwrap().id.0;
    call(f, me, UPDATE, [&uid.to_le_bytes()[..], &accessory.to_le_bytes()].concat());
}

#[test]
fn a_player_takes_a_charm_off() {
    let (mut f, uid, held) = gun();
    assert_eq!(charms(&f, uid, held), (CHARM, CHARM));
    update(&mut f, uid, 0);
    assert_eq!(charms(&f, uid, held), (0, 0));
}

#[test]
fn an_accessory_not_owned_changes_nothing() {
    let (mut f, uid, held) = gun();
    update(&mut f, uid, 130_102);
    assert_eq!(charms(&f, uid, held), (CHARM, CHARM));
}

#[test]
fn a_wounded_player_changes_nothing() {
    let (mut f, uid, held) = gun();
    let a = player(&f.h, 1);
    f.h.sim.world_mut().get_mut::<Player>(a).unwrap().flags |= WOUNDED;
    update(&mut f, uid, 0);
    assert_eq!(charms(&f, uid, held), (CHARM, CHARM));
}

#[test]
fn an_item_without_a_place_for_one_keeps_what_it_has() {
    let (mut f, _, _) = gun();
    let (uid, held) = give(&mut f.h, 1, CHARGE, 1);
    charm(&mut f, uid, held);
    update(&mut f, uid, 0);
    assert_eq!(charms(&f, uid, held), (CHARM, CHARM));
}

#[test]
fn a_charm_survives_the_save() {
    let (f, uid, _) = gun();
    let w = f.h.sim.world();
    let item = w.get::<PlayerInventory>(player(&f.h, 1)).unwrap().containers.item(uid).unwrap();
    let back = load_item(&save_item(item), w.resource::<ItemDefinitions>()).unwrap();
    assert_eq!(back.attachment(), CHARM);
}

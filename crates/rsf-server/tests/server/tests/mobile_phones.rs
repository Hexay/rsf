//! A mobile phone's number: its own from the moment the item is made, listed while a player carries it.

use bevy_ecs::prelude::*;
use serde_json::json;

use super::cassettes::saved;
use super::damage_fixture::{Fight, player};
use super::held_tools::content_and_items;
use super::metabolism_fixture::give;
use super::persist::restart;
use crate::deployable::media::phone::{Phone, call_phone};
use crate::deployable::media::phone_book::telephone;
use crate::entity::held::{clear_owner_player, set_owner_player};
use crate::entity::{NetId, NetIndex};
use crate::sim::Content;

const ITEM: i32 = 763_101;
const MOBILE: u32 = 0x7631_0001;
const RINGING: i32 = 2;

fn content() -> Content {
    let path = "assets/test/mobilephone.weapon.prefab";
    let item = json!({"itemid": ITEM, "shortname": "test.mobilephone", "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Tool",
        "condition": {"enabled": false, "max": 0.0}, "components": [{"$type": "ItemModEntity", "entityPrefab": path, "playerOnlyEntity": false}]});
    content_and_items(
        |entities, _| {
            entities.push(json!({"prefabID": MOBILE, "path": path, "type": "MobilePhone", "typeChain": ["MobilePhone", "HeldEntity", "BaseEntity"],
                "fields": {"handBone": "r_prop"}}));
        },
        vec![item],
    )
}

fn at(w: &World, id: u64) -> Entity {
    w.resource::<NetIndex>().0[&NetId(id)]
}

/// The number in the phone's own snapshot.
fn number(w: &World, id: u64) -> i32 {
    saved(w, id).telephone.map_or(0, |t| t.phone_number)
}

struct Two {
    f: Fight,
    mine: u64,
    theirs: u64,
}

fn two() -> Two {
    let mut f = Fight::with(content());
    let (_, mine) = give(&mut f.h, 1, ITEM, 1);
    let (_, theirs) = give(&mut f.h, 2, ITEM, 1);
    Two { f, mine, theirs }
}

#[test]
fn a_mobile_phone_nobody_used_yet_can_be_called() {
    let mut t = two();
    let w = t.f.h.sim.world_mut();
    let theirs = number(w, t.theirs);
    assert!((10_000_000..99_990_000).contains(&theirs), "{theirs}");
    assert_ne!(theirs, number(w, t.mine));
    let (me, them) = (at(w, t.mine), at(w, t.theirs));
    call_phone(w, me, theirs);
    assert_eq!(w.get::<Phone>(them).unwrap().state, RINGING);
}

#[test]
fn it_is_listed_only_on_a_player() {
    let mut t = two();
    let b = player(&t.f.h, 2);
    let w = t.f.h.sim.world_mut();
    let (n, e) = (number(w, t.theirs), at(w, t.theirs));
    clear_owner_player(w, NetId(t.theirs));
    assert_eq!(telephone(w, n), None);
    set_owner_player(w, NetId(t.theirs), b);
    assert_eq!(telephone(w, n), Some(e));
}

#[test]
fn a_number_another_phone_has_is_drawn_again_on_the_player() {
    let mut t = two();
    let b = player(&t.f.h, 2);
    let w = t.f.h.sim.world_mut();
    let (mine, e) = (number(w, t.mine), at(w, t.theirs));
    clear_owner_player(w, NetId(t.theirs));
    w.get_mut::<Phone>(e).unwrap().number = mine;
    set_owner_player(w, NetId(t.theirs), b);
    let n = number(w, t.theirs);
    assert_ne!(n, mine);
    assert_eq!(telephone(w, n), Some(e));
    assert_eq!(telephone(w, mine), Some(at(w, t.mine)));
}

#[test]
fn it_keeps_its_number_over_a_restart() {
    let t = two();
    let before = number(t.f.h.sim.world(), t.theirs);
    let mut h = restart(t.f.h.sim.world(), content());
    let w = h.sim.world_mut();
    assert_eq!(number(w, t.theirs), before);
    let e = at(w, t.theirs);
    assert_eq!(telephone(w, before), Some(e));
}

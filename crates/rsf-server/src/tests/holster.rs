//! Holstered weapons on the body (`PlayerInventory.UpdatedVisibleHolsteredItems`): shown to the
//! other players 0.1 s after a holdable item lands in the inventory, the most hostile per slot,
//! moved to the hand while held. Prefab values are 26139947's spear and stone hatchet.

use std::time::Duration;

use serde_json::{Value, json};

use super::damage_fixture::{A_ROCK, Fight, truth_files as fight_files};
use super::harness::*;
use super::metabolism_fixture::{give, hold_a};
use crate::entity::held::{Held, Vis, entity_flags};
use crate::entity::saved::LimitNetworking;
use crate::entity::{NetId, NetIndex};
use crate::sim::Content;

const SPEAR: i32 = 1_540_934_679;
const HATCHET: i32 = -1_583_967_946;
const SPINE3: u32 = 1_031_402_764;
const R_PROP: u32 = 3_079_023_150;

fn weapon(id: u32, path: &str, score: f32) -> Value {
    json!({"prefabID": id, "path": path, "type": "BaseMelee",
           "typeChain": ["BaseMelee", "AttackEntity", "HeldEntity", "BaseEntity"],
           "fields": {"handBone": "r_prop", "hostileScore": score,
                      "holsterInfo": {"slot": "BACK", "displayWhenHolstered": true, "holsterBone": "spine3"}}})
}

fn item(id: i32, name: &str, held: &str) -> Value {
    json!({"itemid": id, "shortname": name, "stackable": 1, "flags": "0", "itemType": "Generic",
           "category": "Weapon", "condition": {"enabled": false, "max": 0.0},
           "components": [{"$type": "ItemModEntity", "entityPrefab": held, "playerOnlyEntity": false}]})
}

fn content() -> Content {
    let mut files = fight_files();
    let spear = "assets/prefabs/weapons/wooden spear/spear_wooden.entity.prefab";
    let hatchet = "assets/prefabs/weapons/stone hatchet/stonehatchet.entity.prefab";
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(weapon(2_828_546_575, spear, 4.0));
    e.push(weapon(1_000_001, hatchet, 1.0));
    files[1] = Value::Array(e).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(item(SPEAR, "spear.wooden", spear));
    items.push(item(HATCHET, "stonehatchet", hatchet));
    files[3] = Value::Array(items).to_string();
    Content {
        truth: crate::truth::parse(&files).unwrap(),
        ..Default::default()
    }
}

/// (vis, parent bone, Disabled, limitNetworking)
fn state(f: &Fight, id: u64) -> (Vis, u32, bool, bool) {
    let w = f.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    let h = w.get::<Held>(e).unwrap();
    (h.vis, h.bone, h.flags & entity_flags::DISABLED != 0, w.get::<LimitNetworking>(e).is_some())
}

#[test]
fn a_given_spear_shows_on_the_back_after_the_invoke() {
    let mut f = Fight::with(content());
    let (_, spear) = give(&mut f.h, 1, SPEAR, 1);
    f.h.advance(Duration::from_millis(50));
    assert_eq!(state(&f, spear), (Vis::Invis, R_PROP, true, true), "not before 0.1 s");
    let out = f.h.advance(Duration::from_millis(110));
    assert_eq!(state(&f, spear), (Vis::Holster, SPINE3, false, false));
    let out = [out, f.h.advance(NET)].concat();
    let seen = packets(&out, 2).into_iter().any(|p| match p {
        rsf_net::Packet::Entities(e) => {
            e.entity.base_networkable.as_ref().is_some_and(|n| n.uid.0 == spear)
                && e.entity.parent.as_ref().is_some_and(|p| (p.uid.0, p.bone) == (A_ID, SPINE3))
        }
        _ => false,
    });
    assert!(seen, "B gets the holstered spear on A's spine3");
}

#[test]
fn one_weapon_per_slot_the_held_one_moves_to_the_hand() {
    let mut f = Fight::with(content());
    let (_, hatchet) = give(&mut f.h, 1, HATCHET, 1);
    let (spear_uid, spear) = give(&mut f.h, 1, SPEAR, 1);
    f.h.advance(Duration::from_millis(10));
    f.h.advance(Duration::from_millis(200));
    assert_eq!(state(&f, spear).0, Vis::Holster, "most hostile first");
    assert_eq!(state(&f, hatchet).0, Vis::Invis);
    hold_a(&mut f, spear_uid);
    assert_eq!(state(&f, spear), (Vis::Hand, R_PROP, false, false));
    assert_eq!(state(&f, hatchet).0, Vis::Holster, "the back slot is free while the spear is deployed");
    hold_a(&mut f, A_ROCK);
    assert_eq!(state(&f, spear), (Vis::Holster, SPINE3, false, false));
    assert_eq!(state(&f, hatchet), (Vis::Invis, R_PROP, true, true));
}

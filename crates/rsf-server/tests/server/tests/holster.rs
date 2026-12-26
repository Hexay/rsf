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
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::Prefabs;
use crate::world::WorldInfo;

pub(super) const SPEAR: i32 = 1_540_934_679;
const HATCHET: i32 = -1_583_967_946;
const SPINE3: u32 = 1_031_402_764;
const R_PROP: u32 = 3_079_023_150;
pub(super) const BOX: i32 = -180_129_657;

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

pub(super) fn content() -> Content {
    let mut files = fight_files();
    let deployer = "assets/prefabs/deployable/woodenbox/box_wooden.item.prefab";
    let spear = "assets/prefabs/weapons/wooden spear/spear_wooden.entity.prefab";
    let hatchet = "assets/prefabs/weapons/stone hatchet/stonehatchet.entity.prefab";
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(weapon(2_828_546_575, spear, 4.0));
    e.push(weapon(1_000_001, hatchet, 1.0));
    e.push(json!({"prefabID": 1_000_002, "path": deployer, "type": "Deployer",
                  "typeChain": ["Deployer", "Planner", "HeldEntity", "BaseEntity"],
                  "fields": {"handBone": "r_prop"}}));
    files[1] = Value::Array(e).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(item(SPEAR, "spear.wooden", spear));
    items.push(item(HATCHET, "stonehatchet", hatchet));
    items.push(json!({"itemid": BOX, "shortname": "box.wooden", "stackable": 3, "flags": "0",
           "itemType": "Generic", "category": "Items", "condition": {"enabled": false, "max": 0.0},
           "components": [{"$type": "ItemModEntity", "entityPrefab": deployer, "playerOnlyEntity": true}]}));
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
fn killing_a_hidden_held_entity_destroys_it_twice_for_its_owner_once_for_others() {
    let mut f = Fight::with(content());
    let torch = A_ID + 7;
    let w = f.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(torch)];
    assert!(w.get::<LimitNetworking>(e).is_some());
    crate::entity::kill::kill(w, e);
    let out = f.h.advance(NET);
    let destroys = |conn| {
        packets(&out, conn)
            .into_iter()
            .filter(|p| matches!(p, rsf_net::Packet::EntityDestroy(d) if d.id == torch))
            .count()
    };
    assert_eq!((destroys(1), destroys(2)), (2, 1));
}

/// Destroys (owner, viewer `away` m off) for a killed spear in the owner's hand, its prefab `networkRange` Small.
fn shown_kill_destroys(away: f32) -> (usize, usize) {
    let mut f = Fight::with(content());
    let (uid, spear) = give(&mut f.h, 1, SPEAR, 1);
    hold_a(&mut f, uid);
    f.a_item = uid;
    let x = f.a_pos.x + away;
    f.b_pos = Vec3::new(x, f.h.sim.world().resource::<WorldInfo>().height.height(x, f.a_pos.z), f.a_pos.z);
    let b = super::damage_fixture::player(&f.h, 2);
    crate::entity::antihack::teleport(f.h.sim.world_mut(), b, f.b_pos);
    // Gotcha: a teleported viewer regroups up to 5 s later and drops its old far cells in a pass after that.
    for _ in 0..16 {
        f.wait(0.5);
    }
    let shown = state(&f, spear);
    assert_eq!((shown.0, shown.3), (Vis::Hand, false));
    let w = f.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(spear)];
    let prefab = w.get::<Networkable>(e).unwrap().prefab_id;
    w.resource_mut::<Prefabs>().get_mut(prefab).unwrap().network_range = Some("Small".to_owned());
    crate::entity::kill::kill(w, e);
    let out = f.h.advance(Duration::from_millis(5));
    let count = |conn| packets(&out, conn).iter().filter(|p| matches!(p, rsf_net::Packet::EntityDestroy(d) if d.id == spear)).count();
    (count(1), count(2))
}

#[test]
fn a_killed_shown_item_leaves_for_its_own_ranges_cell() {
    assert_eq!(shown_kill_destroys(200.0), (2, 1), "in the player's Medium range, not in the item's Small one");
    assert_eq!(shown_kill_destroys(40.0), (2, 2));
}

#[test]
fn a_split_onto_an_occupied_slot_parks_first_and_recreates_its_held_entity() {
    let mut f = Fight::with(content());
    let (stack, _) = give(&mut f.h, 1, BOX, 3);
    let mut args = stack.to_le_bytes().to_vec();
    args.extend((A_ID + 2).to_le_bytes());
    args.push(0);
    args.extend(1u32.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    let msg = super::metabolism_fixture::rpc(A_ID, crate::entity::rpc_inventory::MOVE_ITEM, args);
    let mut out = f.h.send(1, msg);
    out.extend(f.h.advance(NET));
    let w = f.h.sim.world();
    let p = super::damage_fixture::player(&f.h, 1);
    let belt = &w.get::<crate::entity::inventory::PlayerInventory>(p).unwrap().containers.0[crate::item::moves::BELT];
    let part = &belt.items[belt.slot(0).unwrap()];
    assert_eq!((part.itemid, part.amount), (BOX, 1));
    // The part's uid, its parked held entity (killed in the swap), then the one it keeps.
    assert_eq!(part.held_entity, part.uid + 2);
    let parked = part.uid + 1;
    let destroys = packets(&out, 1)
        .into_iter()
        .filter(|p| matches!(p, rsf_net::Packet::EntityDestroy(d) if d.id == parked))
        .count();
    assert_eq!(destroys, 2);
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

#[test]
fn a_dead_owners_holstered_weapon_is_destroyed_once_for_a_viewer() {
    let mut f = Fight::with(content());
    let (_, spear) = give(&mut f.h, 1, SPEAR, 1);
    f.h.advance(Duration::from_millis(10));
    f.h.advance(Duration::from_millis(200));
    f.h.advance(NET);
    assert_eq!(state(&f, spear).0, Vis::Holster);
    let a = super::damage_fixture::player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(spear)];
    // The fixture's view spans the origin's cell, where the unparented spear's local pose lands;
    // on a real map nobody near the dead player sees it.
    let owner = w.get_mut::<Held>(e).unwrap().owner.take();
    let origin = crate::entity::regroup::grid_group(w, e);
    w.get_mut::<Held>(e).unwrap().owner = owner;
    for conn in [1, 2] {
        w.resource_mut::<crate::entity::groups::Groups>().unsubscribe(origin, crate::net::ConnId(conn));
    }
    crate::combat::wounded::die(w, a, None);
    let out = f.h.advance(NET);
    let destroys = packets(&out, 2)
        .into_iter()
        .filter(|p| matches!(p, rsf_net::Packet::EntityDestroy(d) if d.id == spear))
        .count();
    assert_eq!(destroys, 1, "the owner's group's leave, not also the limit's");
}

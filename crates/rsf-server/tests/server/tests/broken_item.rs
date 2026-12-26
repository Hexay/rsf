//! `Item.OnBroken` of a player's items: the active one by `global.breakitem` and by a swing, a worn
//! one by a hit, a gun's attachments by its shots.

use rsf_net::{ConsoleCommandC2S, Packet, Payload};
use serde_json::{Value, json};

use super::craft_fixture::lines;
use super::damage_fixture::*;
use super::guns_fixture::{gun_files, gunner_with};
use super::harness::*;
use crate::base::flags;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex};
use crate::item::Item;
use crate::item::container::{Accept, ItemContainer};
use crate::item::moves::{MAIN, WEAR};
use crate::item_create::create;
use crate::net::{ConnId, NetCommand};
use crate::sim::Content;
use crate::truth::StringPool;

const ITEM_BREAK: (&str, u32) = ("assets/bundled/prefabs/fx/item_break.prefab", 7_200_001);
const ARMOR_BREAK: (&str, u32) = ("assets/bundled/prefabs/fx/armor_break.prefab", 7_200_002);
const SILENCER_BREAK: (&str, u32) = ("assets/test/silencer-break.prefab", 7_200_003);
const TOAST: &str = "error_activeitembroken";
const ROCK: i32 = 963_906_841;
const SILENCER: i32 = 9206;

fn pool(h: &mut Harness) {
    let mut pool = h.sim.world_mut().resource_mut::<StringPool>();
    for (path, id) in [ITEM_BREAK, ARMOR_BREAK, SILENCER_BREAK] {
        pool.insert(path, id);
    }
}

fn effects(out: &[NetCommand], conn: u64, id: u32) -> usize {
    packets(out, conn).iter().filter(|p| matches!(p, Packet::Effect(e) if e.0.pooledstringid == id)).count()
}

fn toasts(out: &[NetCommand]) -> usize {
    lines(out).iter().filter(|l| l.contains(TOAST)).count()
}

/// A fight whose rock is `repairable`, player A an admin.
fn fight(repairable: bool) -> Fight {
    let mut files = truth_files();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.iter_mut().filter(|i| i["shortname"] == "rock").for_each(|i| i["condition"]["repairable"] = json!(repairable));
    files[3] = Value::Array(items).to_string();
    let mut f = Fight::with(Content { truth: crate::truth::parse(&files).unwrap(), ..content() });
    crate::conn::connection_mut(f.h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
    pool(&mut f.h);
    f
}

fn rock(f: &Fight) -> Option<Item> {
    let inv = f.h.sim.world().get::<PlayerInventory>(player(&f.h, 1)).unwrap();
    inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == ROCK).cloned()
}

fn break_active(f: &mut Fight) -> Vec<NetCommand> {
    let mut out = f.h.send(1, ConsoleCommandC2S("global.breakitem".into()).encode().unwrap());
    out.extend(f.wait(0.2));
    out
}

#[test]
fn a_repairable_item_stays_broken_and_is_announced_once() {
    let mut f = fight(true);
    let held = rock(&f).unwrap().held_entity;
    let out = break_active(&mut f);
    assert_eq!((toasts(&out), effects(&out, 1, ITEM_BREAK.1)), (1, 1));
    assert_eq!(rock(&f).unwrap().condition.unwrap().0, 0.0);
    let w = f.h.sim.world();
    assert!(flags::has(w, w.resource::<NetIndex>().0[&NetId(held)], flags::BROKEN));
    let again = break_active(&mut f);
    assert_eq!((toasts(&again), effects(&again, 1, ITEM_BREAK.1)), (0, 0));
}

#[test]
fn an_unrepairable_tool_is_gone_at_the_heartbeat_after_the_swing_that_breaks_it() {
    let mut f = fight(false);
    let (e, held) = (player(&f.h, 1), rock(&f).unwrap().held_entity);
    let mut inv = f.h.sim.world_mut().get_mut::<PlayerInventory>(e).unwrap();
    inv.containers.0.iter_mut().flat_map(|c| &mut c.items).filter(|i| i.itemid == ROCK).for_each(|i| i.condition = Some((0.01, 100.0)));
    let mut out = f.swing(SPINE2, 1.2);
    out.extend(f.wait(0.2));
    assert_eq!((toasts(&out), effects(&out, 1, ITEM_BREAK.1)), (1, 1));
    assert_eq!(rock(&f).map(|i| i.amount), Some(0), "listed until DoRemoves");
    f.wait(1.0);
    assert!(rock(&f).is_none());
    assert!(!f.h.sim.world().resource::<NetIndex>().0.contains_key(&NetId(held)));
}

#[test]
fn broken_armour_plays_its_effect_and_comes_off() {
    let mut f = fight(false);
    let b = f.b();
    let w = f.h.sim.world_mut();
    let mut jacket = create(w, JACKET, 1).unwrap();
    jacket.condition = Some((1.0, 75.0));
    w.get_mut::<PlayerInventory>(b).unwrap().containers.0[WEAR].insert(jacket).unwrap();
    let mut out = f.swing(SPINE2, 1.2);
    out.extend(f.wait(0.2));
    assert_eq!((effects(&out, 2, ARMOR_BREAK.1), effects(&out, 2, ITEM_BREAK.1)), (1, 0));
    let jacket = |f: &Fight| f.h.sim.world().get::<PlayerInventory>(b).unwrap().containers.0[WEAR].items.iter().find(|i| i.itemid == JACKET).map(|i| i.amount);
    assert_eq!(jacket(&f), Some(0), "listed until DoRemoves");
    f.wait(1.0);
    assert_eq!(jacket(&f), None);
}

/// 26139947's soda can silencer: `ConditionLossMultiplier` 5 and a `condition.breakEffect`.
fn silenced_content() -> Content {
    let mut files = gun_files();
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let path = "assets/test/silencer.entity.prefab";
    entities.push(json!({"prefabID": 2_109_206, "path": path, "type": "ProjectileWeaponMod",
        "typeChain": ["ProjectileWeaponMod", "BaseEntity"], "fields": {"isSilencer": true, "ConditionLossMultiplier": 5.0}}));
    files[1] = Value::Array(entities).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": SILENCER, "shortname": "test.silencer", "stackable": 1, "flags": "0", "itemType": "Generic",
        "condition": {"enabled": true, "max": 100.0, "repairable": true, "breakEffect": SILENCER_BREAK.0},
        "components": [{"$type": "ItemModEntity", "entityPrefab": path}]}));
    files[3] = Value::Array(items).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

#[test]
fn a_shot_wears_the_attachments_and_a_broken_one_leaves_the_gun() {
    let mut g = gunner_with(silenced_content());
    pool(&mut g.h);
    let e = player(&g.h, 1);
    let w = g.h.sim.world_mut();
    let mut inside = ItemContainer::server_initialize(900_001, 4, 0x40, 0, Accept::Any);
    for condition in [2.0, 1.0] {
        let mut mod_item = create(w, SILENCER, 1).unwrap();
        mod_item.condition = Some((condition, 100.0));
        inside.insert(mod_item).unwrap();
    }
    let mut inv = w.get_mut::<PlayerInventory>(e).unwrap();
    let (c, i) = inv.containers.find(g.item).unwrap();
    inv.containers.0[c].items[i].contents = Some(Box::new(inside));
    let mut out = g.fire(1, (0.0, 0.0, 1.0));
    out.extend(g.wait(0.2));
    assert_eq!((effects(&out, 1, SILENCER_BREAK.1), toasts(&out)), (1, 0));
    let inv = g.h.sim.world().get::<PlayerInventory>(e).unwrap();
    let worn = |c: &ItemContainer| c.items.iter().filter(|i| i.itemid == SILENCER).map(|i| i.condition.unwrap().0).collect::<Vec<_>>();
    assert_eq!(worn(inv.containers.item(g.item).unwrap().contents.as_ref().unwrap()), [0.75]);
    assert_eq!(worn(&inv.containers.0[MAIN]), [0.0]);
}

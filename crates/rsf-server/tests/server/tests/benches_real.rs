//! The mixing tables with the game's own recipes and items (`RSF_TRUTH`, default out/truth/26139947;
//! `RSF_SCRIPTABLES`: another scriptables.json than that directory's).

use std::path::PathBuf;

use bevy_ecs::prelude::*;
use serde_json::{Map, Value};

use super::benches::{COOKING, MIXING};
use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use super::persist::restart;
use crate::base::flags::{ON, RESERVED9};
use crate::blueprints::player::unlock;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetId, NetIndex, Networkable, Transform};

const CHARCOAL: i32 = -1_938_052_175;
const SULFUR: i32 = -1_581_843_485;
const POWDER: i32 = -265_876_753;
const FUEL: i32 = -946_369_541;
const METAL: i32 = 69_511_070;
const EXPLOSIVES: i32 = -592_016_202;
const RED_BERRY: i32 = 1_272_194_103;
const HEALING_TEA: i32 = -929_092_070;
const WHEAT: i32 = 1_178_325_727;
const BREAD: i32 = 281_099_360;

pub(super) fn json(path: PathBuf) -> Value {
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

pub(super) fn truth_dir() -> PathBuf {
    std::env::var_os("RSF_TRUTH").map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947"), PathBuf::from)
}

/// The real lists under the names the fixture's tables have, and the items they name.
fn real() -> Extra {
    let truth = truth_dir();
    let all = json(std::env::var_os("RSF_SCRIPTABLES").map_or_else(|| truth.join("scriptables.json"), PathBuf::from));
    let mut scriptables: Map<String, Value> =
        all.as_object().unwrap().iter().filter(|(k, _)| k.starts_with("Recipe")).map(|(k, v)| (k.clone(), v.clone())).collect();
    for (ours, list) in [("RecipeList:Mix", "RecipeList:MixingTable.RecipeList"), ("RecipeList:Cook", "RecipeList:CookingWorkbench.RecipeList")] {
        scriptables.insert(ours.into(), scriptables[list].clone());
    }
    let named = Value::Object(scriptables.clone()).to_string();
    let of_a_recipe = |i: &&Value| named.contains(&format!("\"item:{}\"", i["shortname"].as_str().unwrap()));
    let items = json(truth.join("items.json")).as_array().unwrap().iter().filter(of_a_recipe).map(plain).collect();
    Extra { items, scriptables, learnable: vec![POWDER, EXPLOSIVES], ..Default::default() }
}

/// `item` without what names a prefab the fixture's string pool lacks.
pub(super) fn plain(item: &Value) -> Value {
    const KEPT: [&str; 8] = ["itemid", "shortname", "stackable", "category", "flags", "itemType", "rarity", "condition"];
    let mut out: Map<String, Value> = KEPT.iter().map(|&k| (k.into(), item[k].clone())).collect();
    let dish = item["components"].as_array().unwrap().iter().filter(|c| c["$type"] == "ItemModCookingWorkbench");
    out.insert("components".into(), dish.cloned().collect());
    out.into()
}

fn lab() -> Lab {
    Lab::joined(Harness::with_content(|c| c.blueprints.db = Some(None), content(&real())))
}

fn learn(l: &mut Lab, itemid: i32) {
    let player = l.player;
    unlock(l.c.h.sim.world_mut(), player, itemid);
}

fn slots(l: &Lab, t: Entity) -> Vec<(i32, i32)> {
    (0..5).map_while(|s| l.slot(t, s)).map(|s| (s.0, s.1)).collect()
}

fn powder(l: &mut Lab, t: Entity, amounts: [i32; 4]) {
    for ((slot, item), n) in (0..).zip([SULFUR, CHARCOAL, SULFUR, CHARCOAL]).zip(amounts) {
        l.lay(t, item, slot, n);
    }
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH) with recipes"]
fn gunpowder_needs_its_blueprint_and_returns_what_is_over() {
    let mut l = lab();
    let t = l.open(MIXING);
    powder(&mut l, t, [20; 4]);
    l.switch(t, true);
    assert!(!l.on(t, ON), "blueprint not known");
    learn(&mut l, POWDER);
    l.switch(t, true);
    assert!(l.on(t, ON));
    l.c.run(2.5);
    assert_eq!((l.on(t, ON), slots(&l, t)), (false, vec![(POWDER, 20)]), "clean amounts");

    let mut l = lab();
    learn(&mut l, POWDER);
    let t = l.open(MIXING);
    powder(&mut l, t, [27, 20, 35, 24]);
    l.switch(t, true);
    assert_eq!(slots(&l, t), [(SULFUR, 20), (CHARCOAL, 20), (SULFUR, 20), (CHARCOAL, 20)]);
    assert_eq!((l.has(SULFUR), l.has(CHARCOAL)), (7 + 15, 4));
    l.c.run(2.5);
    assert_eq!(slots(&l, t), [(POWDER, 20)]);
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH) with recipes"]
fn explosives_and_a_tea_take_their_own_time() {
    let mut l = lab();
    learn(&mut l, EXPLOSIVES);
    let t = l.open(MIXING);
    for (slot, (item, n)) in (0..).zip([(POWDER, 50), (FUEL, 3), (SULFUR, 10), (METAL, 10)]) {
        l.lay(t, item, slot, n);
    }
    l.switch(t, true);
    l.c.run(3.5);
    assert!(l.on(t, ON), "4 s");
    l.c.run(1.0);
    assert_eq!((l.on(t, ON), slots(&l, t)), (false, vec![(EXPLOSIVES, 1)]));

    let mut l = lab();
    let t = l.open(MIXING);
    for slot in 0..4 {
        l.lay(t, RED_BERRY, slot, 1);
    }
    l.switch(t, true);
    assert!(l.on(t, ON), "a tea needs no blueprint");
    l.c.run(5.5);
    assert_eq!((l.on(t, ON), slots(&l, t)), (false, vec![(HEALING_TEA, 1)]));
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH) with recipes"]
fn bread_is_laid_out_and_cooked_as_a_dish() {
    let mut l = lab();
    let t = l.open(COOKING);
    l.c.give(WHEAT, 12, 0);
    l.fill(t, 0, 2);
    assert_eq!((slots(&l, t), l.has(WHEAT)), (vec![(WHEAT, 10)], 2));
    l.switch(t, true);
    assert!(l.on(t, ON) && l.on(t, RESERVED9));
    l.c.run(39.5);
    assert!(l.on(t, ON), "two loaves take 40 s");
    l.c.run(1.0);
    assert_eq!((l.on(t, RESERVED9), slots(&l, t)), (false, vec![(BREAD, 2)]));
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH) with recipes"]
fn a_table_saved_mixing_comes_back_off_with_its_ingredients_and_time() {
    let mut l = lab();
    learn(&mut l, POWDER);
    let t = l.open(MIXING);
    powder(&mut l, t, [50; 4]);
    l.switch(t, true);
    l.c.run(2.5);
    assert!(l.on(t, ON));
    let id = l.c.h.sim.world().get::<Networkable>(t).unwrap().id.0;
    let mut h = restart(l.c.h.sim.world(), content(&real()));
    let t = h.sim.world().resource::<NetIndex>().0[&NetId(id)];
    let saved = |h: &Harness| save(h.sim.world(), t, SaveInfo::disk(0.0, 0)).unwrap().mixing_table.unwrap();
    assert!(!crate::base::flags::has(h.sim.world(), t, ON));
    assert_eq!((saved(&h).remaining_mix_time, saved(&h).total_mix_time), (3.0, 5.0));
    h.advance(std::time::Duration::from_secs(6));
    let inv = &h.sim.world().get::<crate::loot::LootInventory>(t).unwrap().0;
    assert_eq!(inv.items.iter().map(|i| i.amount).collect::<Vec<_>>(), [50; 4], "no tick runs on");
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH) with recipes"]
fn a_table_nine_metres_off_at_an_angle_refuses_and_a_near_one_does_not() {
    let mut l = lab();
    learn(&mut l, POWDER);
    l.c.give(SULFUR, 100, 0);
    l.c.give(CHARCOAL, 100, 0);
    let (far, near) = (l.spawn_at(MIXING, 6.0, 6.7), l.spawn_at(MIXING, 1.0, 1.1));
    l.fill(far, 31, 2);
    l.fill(near, 31, 2);
    assert_eq!((slots(&l, far).len(), slots(&l, near).len()), (0, 4));
    let mut at = l.c.h.sim.world_mut().get_mut::<Transform>(near).unwrap();
    let close = at.position;
    (at.position.x, at.position.z) = (close.x + 5.0, close.z + 5.6);
    l.switch(near, true);
    assert!(!l.on(near, ON), "laid out, then out of reach");
    l.c.h.sim.world_mut().get_mut::<Transform>(near).unwrap().position = close;
    l.switch(near, true);
    assert!(l.on(near, ON));
}

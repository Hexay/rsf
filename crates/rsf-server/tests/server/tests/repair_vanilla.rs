//! BaseCombatEntity.DoRepair against vanilla: data/vectors/BaseCombatEntity.DoRepair.jsonl
//! (data/scenarios/repair.txt, repair_own.txt) holds each call's entity health, `lastAttackedTime`,
//! clock and the player's stacks before and after. Ours recomputes the cooldown, RepairCost (with
//! StripComponentRepairCost and the type's `repair_own` fraction), the takes and the health, bit for bit.

use std::path::PathBuf;

use serde_json::Value;

use crate::building::defs::{Cost, grade};
use crate::combat::repair::{cost_list, repaired, takes, total};
use crate::combat::repair_own;
use crate::entity::{NetId, Networkable};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn f32_of(v: &Value) -> Option<f32> {
    let s = v.as_str()?.trim_start_matches("0x");
    u32::from_str_radix(s, 16).ok().map(f32::from_bits)
}

fn stacks(node: &Value) -> Vec<(i32, i32)> {
    let ids = node["inventory.containerMain.itemList.*.info.itemid"].as_array().cloned().unwrap_or_default();
    let n = node["inventory.containerMain.itemList.*.amount"].as_array().cloned().unwrap_or_default();
    ids.iter().zip(&n).map(|(i, a)| (i.as_i64().unwrap() as i32, a.as_i64().unwrap() as i32)).collect()
}

fn amount(s: &[(i32, i32)], id: i32) -> i32 {
    s.iter().filter(|x| x.0 == id).map(|x| x.1).sum()
}

/// BaseCombatEntity.BuildCost: the item's blueprint ingredients.
fn item_cost(truth: &crate::truth::Truth, item: &str) -> Vec<Cost> {
    let bp = truth.items.by_name(item).and_then(|d| truth.blueprints.item_ingredients(d.itemid)).unwrap_or_else(|| panic!("no blueprint for {item}"));
    bp.iter().map(|&(itemid, amount)| Cost { itemid, amount }).collect()
}

#[test]
#[ignore = "needs out/truth/26139947 (or RSF_TRUTH) with itemBlueprints and data/vectors/BaseCombatEntity.DoRepair.jsonl"]
fn do_repair_matches_vanilla() {
    let dir = std::env::var_os("RSF_TRUTH").map_or_else(|| PathBuf::from(ROOT).join("out/truth/26139947"), PathBuf::from);
    let truth = crate::truth::load(&dir).unwrap();
    let src = crate::building::source::BuildingSource::read(&dir, None).unwrap();
    let defs = crate::building::load::defs(&src, &truth.items);
    let text = std::fs::read_to_string(format!("{ROOT}/data/vectors/BaseCombatEntity.DoRepair.jsonl")).unwrap();
    let mut world = bevy_ecs::world::World::new();
    world.insert_resource(truth.prefabs.clone());
    let (mut n, mut fails) = (0, Vec::new());
    for line in text.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let this = v["ent"].as_u64();
        let nodes = v["pre"]["nodes"].as_array().unwrap();
        let ent = &nodes.iter().find(|x| x["id"].as_u64() == this).unwrap()["v"];
        let pl = nodes.iter().find(|x| x["id"].as_u64() != this).unwrap();
        let post = |id: &Value| v["post"]["nodes"].as_array().unwrap().iter().find(|x| x["id"] == *id).map(|x| x["v"].clone());
        let prefab = truth.prefabs.get(ent["prefabID"].as_u64().unwrap() as u32).unwrap();
        let r = &prefab.fields.repair;
        let hp = f32_of(&ent["_health"]).unwrap();
        let since = f32_of(&v["pre"]["clk"][0]).unwrap() - f32_of(&ent["lastAttackedTime"]).unwrap_or(f32::NEG_INFINITY);
        let block = defs.constructions.get(&prefab.id).filter(|c| c.is_building_block);
        let (max, build, fraction) = match block {
            Some(c) => {
                let g = c.grade(ent["grade"].as_i64().unwrap() as i32, ent["skinID"].as_u64().unwrap_or(0)).unwrap();
                (g.max_health, defs.cost_to_build(c, g, grade::NONE, 1.0), 1.0)
            }
            None => {
                let mut build = item_cost(&truth, r.item.as_deref().unwrap());
                // repair_own.txt's balloon carries a T1 armor: its BuildCost joins the balloon's.
                if prefab.is("HotAirBalloon") {
                    build.extend(item_cost(&truth, "hab.armor"));
                }
                (f32_of(&ent["_maxHealth"]).unwrap(), build, repair_own::cost_fraction(prefab))
            }
        };
        let missing = max - hp;
        let have = stacks(&pl["v"]);
        let mut want_stacks = have.clone();
        let want_hp = post(&v["ent"]).and_then(|p| f32_of(&p["_health"])).unwrap_or(hp);
        if let Some(p) = post(&pl["id"]).filter(|p| p.get("inventory.containerMain.itemList.*.amount").is_some()) {
            let ids = p.get("inventory.containerMain.itemList.*.info.itemid").cloned().unwrap_or_else(|| pl["v"]["inventory.containerMain.itemList.*.info.itemid"].clone());
            want_stacks = stacks(&serde_json::json!({"inventory.containerMain.itemList.*.info.itemid": ids,
                "inventory.containerMain.itemList.*.amount": p["inventory.containerMain.itemList.*.amount"]}));
        }
        let (mut got_hp, mut got_stacks) = (hp, have.clone());
        let repaired_entity = Networkable { id: NetId(this.unwrap()), prefab_id: prefab.id, group: None, creation_frame: 0 };
        let e = world.spawn(repaired_entity).id();
        if since > repair_own::cooldown(&world, e) && missing > 0.0 && missing / max > 0.0 {
            let cost = cost_list(&build, fraction, missing / max, r, &truth.items, &truth.blueprints);
            let sum = total(&cost);
            if sum > 0.0 {
                if let Some(t) = takes(&cost, |id| amount(&have, id), missing) {
                    let mut taken = 0;
                    for (id, want) in t {
                        let k = want.min(amount(&got_stacks, id));
                        taken += k;
                        let mut left = k;
                        for s in got_stacks.iter_mut().filter(|s| s.0 == id) {
                            let d = left.min(s.1);
                            s.1 -= d;
                            left -= d;
                        }
                    }
                    got_hp = repaired(hp, missing, taken as f32 / sum, max);
                }
            } else {
                got_hp = repaired(hp, missing, 1.0, max);
            }
        }
        got_stacks.retain(|s| s.1 > 0);
        want_stacks.retain(|s| s.1 > 0);
        if got_hp.to_bits() != want_hp.to_bits() || got_stacks != want_stacks {
            fails.push(format!("{} {}: hp {got_hp} vs {want_hp}, stacks {got_stacks:?} vs {want_stacks:?}", v["src"], prefab.path));
        }
        n += 1;
    }
    assert!(fails.is_empty(), "{} of {n} differ:\n{}", fails.len(), fails.join("\n"));
    assert!(n >= 20, "{n} vectors");
}

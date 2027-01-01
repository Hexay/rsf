//! `HumanNPC.ApplyLoot`: a heavy scientist's `onlyWithLoadoutNamed` slots count only for the one that
//! drew that loadout, asked before the slot's roll.

use bevy_ecs::prelude::{Entity, World};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use crate::combat::corpse::PlayerCorpse;
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::entity::inventory::PlayerInventory;
use crate::entity::spawn::create_entity;
use crate::entity::{Networkable, Transform};
use crate::item::moves::{BELT, MAIN};
use crate::math::Vec3;
use crate::sim::Content;
use crate::spawn_group::NpcDefs;
use crate::truth::loot::LootTables;
use crate::truth::{ItemDefinitions, StringPool};

const HEAVY: u32 = 0x7300_0050;
const CORPSE: u32 = 0x7300_0051;
const HEAVY_PATH: &str = "assets/test/heavy.prefab";

fn content(slots: &[Value]) -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"][HEAVY_PATH] = json!(HEAVY);
    files[0] = pool.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": HEAVY, "path": HEAVY_PATH, "type": "ScientistNPC",
        "typeChain": ["ScientistNPC", "HumanNPC", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 300.0}}));
    e.push(json!({"prefabID": CORPSE, "path": "assets/prefabs/npc/scientist/scientist_corpse.prefab", "type": "NPCPlayerCorpse",
        "typeChain": ["NPCPlayerCorpse", "PlayerCorpse", "LootableCorpse", "BaseCorpse", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    files[1] = Value::Array(e).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    let table = json!([{"prefab": HEAVY_PATH, "loot": {"LootSpawnSlots": slots}}]);
    truth.loot = LootTables::from_json(&table.to_string(), &truth.prefabs).unwrap();
    Content { truth, ..super::damage_fixture::content() }
}

fn slot(amount: f32, probability: f32, only: &str) -> Value {
    let wood = json!({"$name": "Wood", "items": [{"itemDef": "item:wood", "amount": amount, "maxAmount": amount}], "subSpawn": []});
    json!({"definition": wood, "numberToSpawn": 1, "probability": probability, "onlyWithLoadoutNamed": only, "eras": []})
}

fn fight(slots: &[Value]) -> Fight {
    let mut f = Fight::with(content(slots));
    let kit = |name: &str, amount: f32| json!({"name": name, "giveBase": null, "stripMain": true, "stripBelt": true, "stripWear": true,
        "main": [], "wear": [], "belt": [{"item": "wood", "amount": amount, "skin": 0, "blueprint": false}]});
    let npcs = json!({"npcs": {HEAVY_PATH: {"loadoutSets": [kit("Minigun", 1.0), kit("Flamer", 2.0)]}}});
    let w = f.h.sim.world_mut();
    let defs = NpcDefs::parse(&npcs, w.resource::<StringPool>());
    w.insert_resource(defs);
    f
}

/// The amount of the kit's one belt item, and what the corpse's main holds after the kill.
fn kill_heavy(f: &mut Fight) -> (i32, Vec<i32>) {
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let npc = create_entity(w, HEAVY, at, Vec3::ZERO).unwrap();
    let wood = w.resource::<ItemDefinitions>().by_name("wood").unwrap().itemid;
    let belt = &w.get::<PlayerInventory>(npc).unwrap().containers.0[BELT].items;
    assert_eq!(belt.iter().map(|i| i.itemid).collect::<Vec<_>>(), [wood]);
    let kit = belt[0].amount;
    let p = w.get::<Transform>(npc).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(a), npc, damage::BULLET, 10_000.0, p, p);
    crate::melee::on_attacked(w, npc, &mut hit);
    let c = corpse(w);
    let main = w.get::<PlayerCorpse>(c).unwrap().containers[MAIN].items.iter().map(|i| i.amount).collect();
    crate::entity::kill::kill(w, c);
    f.wait(0.1);
    (kit, main)
}

fn corpse(w: &mut World) -> Entity {
    let mut q = w.query::<(Entity, &Networkable)>();
    q.iter(w).find(|(_, n)| n.prefab_id == CORPSE).map(|(e, _)| e).expect("a corpse")
}

#[test]
fn a_heavy_scientist_drops_only_the_gun_loot_of_its_own_loadout() {
    let mut f = fight(&[slot(5.0, 1.0, ""), slot(10.0, 1.0, "Minigun"), slot(20.0, 1.0, "Flamer")]);
    let mut seen = [false; 2];
    for _ in 0..16 {
        let (kit, main) = kill_heavy(&mut f);
        seen[kit as usize - 1] = true;
        assert_eq!(main.iter().sum::<i32>(), if kit == 1 { 15 } else { 25 }, "kit {kit}: {main:?}");
    }
    assert_eq!(seen, [true; 2], "both loadouts came up");
}

#[test]
fn a_slot_of_another_loadout_draws_nothing() {
    let rolls: Vec<Value> = (0..8).map(|i| slot((1 << i) as f32, 0.5, "")).collect();
    let limited: Vec<Value> = rolls.iter().flat_map(|r| [slot(1000.0, 1.0, "Spas"), r.clone()]).collect();
    let (mut plain, mut mixed) = (fight(&rolls), fight(&limited));
    for _ in 0..4 {
        assert_eq!(kill_heavy(&mut plain), kill_heavy(&mut mixed));
    }
}

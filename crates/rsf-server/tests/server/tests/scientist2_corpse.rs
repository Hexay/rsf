//! A killed oil rig guard (`ScientistNPC2`) leaves a `LootableCorpse`: `State_Dead.LootSpawnSlots`
//! in one container, opened by `RPC_LootCorpse` at once, gathered like any corpse.

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use super::harness::packets;
use crate::combat::corpse::PlayerCorpse;
use crate::combat::corpse_loot::RPC_LOOT_CORPSE;
use crate::combat::damage;
use crate::combat::drop_container::DroppedItemContainer;
use crate::combat::hit::HitInfo;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetId,NetIndex, Networkable, Transform};
use crate::loot::panel::Looting;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::loot::LootTables;
use crate::truth::{ItemDefinitions, StringPool};

const SCIENTIST: u32 = 0x7300_0040;
const CORPSE: u32 = 0x7300_0041;
const CRATE: u32 = 0x7300_0042;
const CLIENT_LOOT: u32 = 0x7300_0043;
const DEATH: u32 = 0x7300_0044;
const CORPSE_PATH: &str = "assets/test/scientist2.corpse.prefab";
const DEATH_PATH: &str = "assets/test/death.prefab";

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["rpc_clientlootcorpse"] = json!(CLIENT_LOOT);
    pool["byName"][DEATH_PATH] = json!(DEATH);
    files[0] = pool.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": SCIENTIST, "path": "assets/test/scientist2.prefab", "type": "ScientistNPC2",
        "typeChain": ["ScientistNPC2", "BaseNPC2", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 150.0}}));
    e.push(json!({"prefabID": CORPSE, "path": CORPSE_PATH, "type": "LootableCorpse",
        "typeChain": ["LootableCorpse", "BaseCorpse", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    e.push(json!({"prefabID": CRATE, "path": "assets/test/crate.prefab", "type": "LootContainer",
        "typeChain": ["LootContainer", "StorageContainer", "BaseCombatEntity", "BaseEntity"], "fields": {}}));
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": CORPSE,
        "bounds": {"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": 3.0, "y": 3.0, "z": 3.0}},
        "components": [{"$type": "ResourceDispenser", "$path": "", "gatherType": "Flesh",
            "containedItems": [{"amount": 100.0, "itemDef": "item:wood"}], "finishBonus": [],
            "maxDestroyFractionForFinishBonus": 0.2, "forceFullFinishBonus": false}]}));
    files[2] = c.to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    let ammo = json!({"$name": "Ammo", "items": [{"itemDef": "item:wood", "amount": 5.0, "maxAmount": 5.0}], "subSpawn": []});
    let held = json!({"$name": "Crate", "items": [], "subSpawn": [{"category": ammo, "weight": 1, "extraSpawns": 0}]});
    let table = json!([{"prefab": "assets/test/crate.prefab", "loot": {"lootDefinition": held}}]);
    truth.loot = LootTables::from_json(&table.to_string(), &truth.prefabs).unwrap();
    let slot = |n: i32, p: f32| json!({"definition": "LootSpawn:Ammo", "eras": [], "numberToSpawn": n, "onlyWithLoadoutNamed": "", "probability": p});
    let gen2 = json!({"rootMotion": {}, "prefabs": [{"prefabID": SCIENTIST, "fsm": {"dead": {
        "CorpsePrefab": CORPSE_PATH, "DeathEffect": DEATH_PATH, "LootSpawnSlots": [slot(2, 1.0), slot(3, -1.0)], "staticDeathAnim": null,
        "forwardMotionDeathAnim": null, "swimmingDeathAnim": null, "ragdollWhenAnimRemainingTimeIsBelow": 0.5,
        "peacefulNaturalDeath": false, "peacefulDeathSettleTime": 6.0}}}]});
    crate::truth::corpse_prefabs::apply(&mut truth.prefabs, &mut truth.loot, &gen2.to_string()).unwrap();
    Content { truth, ..super::damage_fixture::content() }
}

/// Player A shoots a guard 2 m away dead; the guard's id and place.
fn shoot_guard(f: &mut Fight) -> (NetId, Vec3) {
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let guard = crate::entity::spawn::spawn_prefab(w, SCIENTIST, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, guard);
    let id = w.get::<Networkable>(guard).unwrap().id;
    let at = w.get::<Transform>(guard).unwrap().position;
    let mut hit = HitInfo::new_damage(Some(a), guard, damage::BULLET, 1000.0, at.into(), at.into());
    crate::melee::on_attacked(w, guard, &mut hit);
    (id, at)
}

/// Its corpse.
fn kill_guard(f: &mut Fight) -> (Entity, u64) {
    let (id, _) = shoot_guard(f);
    f.wait(0.6);
    let w = f.h.sim.world_mut();
    assert!(!w.resource::<NetIndex>().0.contains_key(&id), "the guard is killed 0.5 s after its corpse drops");
    let mut q = w.query::<(Entity, &Networkable)>();
    q.iter(w).find(|(_, n)| n.prefab_id == CORPSE).map(|(e, n)| (e, n.id.0)).expect("a corpse")
}

fn wood(f: &Fight) -> i32 {
    f.h.sim.world().resource::<ItemDefinitions>().by_name("wood").unwrap().itemid
}

#[test]
fn a_dying_rig_guard_is_heard_once_where_it_stood() {
    let mut f = Fight::with(content());
    let (_, at) = shoot_guard(&mut f);
    let out = packets(&f.wait(0.6), 1);
    let cries: Vec<_> = out.iter().filter_map(|p| if let Packet::Effect(x) = p { Some(&x.0) } else { None }).filter(|x| x.pooledstringid == DEATH).collect();
    let [cry] = cries[..] else { panic!("{} death effects", cries.len()) };
    assert_eq!([cry.origin.x, cry.origin.y, cry.origin.z], [at.x, at.y, at.z]);
    assert_eq!([cry.normal.x, cry.normal.y, cry.normal.z], [0.0, 1.0, 0.0]);
    assert_eq!((cry.entity.0, cry.source), (0, 0));
}

#[test]
fn a_killed_rig_guard_is_looted_through_its_corpse() {
    let mut f = Fight::with(content());
    let (corpse, id) = kill_guard(&mut f);
    let out = f.h.send(1, RpcMessage { entity: id, name_id: RPC_LOOT_CORPSE, args: Vec::new() }.encode().unwrap());
    let client = f.h.sim.world().resource::<StringPool>().get("RPC_ClientLootCorpse");
    assert!(packets(&out, 1).iter().any(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == client)), "the loot panel opens");
    let w = f.h.sim.world();
    assert_eq!(w.get::<Looting>(player(&f.h, 1)).map(|l| l.containers.len()), Some(1));
    let c = w.get::<PlayerCorpse>(corpse).unwrap();
    assert_eq!(c.player_name, "ScientistNPC2", "no PrefabInformation title: the type's name");
    assert_eq!(c.containers[0].capacity, 24);
    let held: Vec<(i32, i32)> = c.containers[0].items.iter().map(|i| (i.itemid, i.amount)).collect();
    assert_eq!(held, [(wood(&f), 10)], "two rolls of the sure slot, none of the impossible one");
}

#[test]
fn a_rig_guards_corpse_keeps_its_loot_over_a_save_and_tells_no_client() {
    let mut f = Fight::with(content());
    let (corpse, _) = kill_guard(&mut f);
    let w = f.h.sim.world_mut();
    let sent = save(w, corpse, SaveInfo { for_disk: false, ..SaveInfo::disk(0.0, 0) }).unwrap();
    let shown = sent.lootable_corpse.unwrap();
    assert_eq!((shown.player_name.as_deref(), shown.streamer_name, shown.private_data), (Some("ScientistNPC2"), None, None));
    assert!(sent.storage_box.is_none(), "only a player's corpse shows its clothes");
    let disk = save(w, corpse, SaveInfo::disk(0.0, 0)).unwrap();
    let before = w.entity_mut(corpse).take::<PlayerCorpse>().unwrap();
    crate::persist::rehydrate::corpse(w, corpse, &disk);
    let after = w.get::<PlayerCorpse>(corpse).unwrap();
    assert_eq!((after.containers.len(), &after.player_name), (1, &before.player_name));
    let items = |c: &PlayerCorpse| c.containers[0].items.iter().map(|i| (i.uid, i.itemid, i.amount)).collect::<Vec<_>>();
    assert_eq!(items(after), items(&before));
}

#[test]
fn a_killed_rig_guards_corpse_is_gathered_and_leaves_its_loot_in_a_bag() {
    let mut f = Fight::with(content());
    let (corpse, id) = kill_guard(&mut f);
    let a = player(&f.h, 1);
    let itemid = wood(&f);
    let w = f.h.sim.world_mut();
    let at = w.get::<Transform>(corpse).unwrap().position.into();
    let had = crate::building::pay::get_amount(w, a, itemid);
    let mut hit = HitInfo::new_damage(Some(a), corpse, damage::SLASH, 25.0, at, at);
    hit.can_gather = true;
    crate::melee::on_attacked(w, corpse, &mut hit);
    assert!(crate::building::pay::get_amount(w, a, itemid) > had, "the corpse is gathered");
    f.wait(301.0);
    assert!(!f.h.sim.world().resource::<NetIndex>().0.contains_key(&NetId(id)), "server.corpsedespawn removes it");
    let w = f.h.sim.world_mut();
    let bags: Vec<_> = w.query::<&DroppedItemContainer>().iter(w).map(|b| b.player_name.clone()).collect();
    assert_eq!(bags, [Some("ScientistNPC2".to_owned())]);
}

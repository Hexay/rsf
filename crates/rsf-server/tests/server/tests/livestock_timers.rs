//! The dung and age `PersistentTimer` `Fire`s (`crate::livestock::{dung, age}`), run directly: no
//! regress window lasts a timer. A trusted, fed cow drops dung and re-arms; a stranger's only
//! re-arms; an adult's age timer kills it (DieOfOldAge).

use bevy_ecs::prelude::{Entity, World};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use super::harness::Harness;
use super::livestock::{patch_truth, spawn_cow};
use crate::combat::hurt::Combat;
use crate::entity::Transform;
use crate::entity::invoke::{Invoke, due_at};
use crate::entity::saved::Restored;
use crate::entity::world_item::WorldItem;
use crate::livestock::{Timer, run_timer};
use crate::math::Vec3;
use crate::sim::Content;
use rsf_proto::generated::protobuf::LivestockNeed;

const DUNG: i32 = 2_000_001;

fn content() -> Content {
    Content { truth: crate::truth::parse(&files()).unwrap(), ..Default::default() }
}

/// The fixture's truth with the cow's dung and age fields and the dung item.
fn files() -> Vec<String> {
    let mut files = truth_files();
    patch_truth(&mut files);
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let cow = e.last_mut().unwrap()["fields"].as_object_mut().unwrap();
    cow.insert("DungItem".into(), json!("item:horsedung"));
    cow.insert("DungInterval".into(), json!(600.0));
    cow.insert("TimeToGrow".into(), json!(3600.0));
    files[1] = Value::Array(e).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": DUNG, "shortname": "horsedung", "stackable": 100, "flags": "0",
        "itemType": "Generic", "category": "Resources"}));
    files[3] = Value::Array(items).to_string();
    files
}

/// A fed cow at the fixture's player A, trusting user 1 for `seconds`.
fn cow(f: &mut Fight, seconds: f32) -> Entity {
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let w = f.h.sim.world_mut();
    let c = spawn_cow(w, at, 1, seconds, false);
    let l = w.get_mut::<Restored>(c).unwrap().into_inner().0.livestock_animal.as_mut().unwrap();
    l.needs = vec![LivestockNeed { need_value: 1.0, need_tick: 0.0 }; 3];
    c
}

fn dung_near(w: &mut World, at: Vec3) -> usize {
    let mut q = w.query::<(&WorldItem, &Transform)>();
    let near = |p: Vec3| (p.x - at.x).abs() < 0.2 && (p.y - at.y).abs() < 0.2 && (p.z - at.z).abs() < 0.2;
    q.iter(w).filter(|(i, t)| i.0.itemid == DUNG && near(t.position)).count()
}

#[test]
fn a_trusted_fed_cow_drops_dung_and_re_arms() {
    let mut f = Fight::with(content());
    let c = cow(&mut f, 300.0);
    let w = f.h.sim.world_mut();
    let at = w.get::<Transform>(c).unwrap().position;
    run_timer(w, c, Timer::Dung);
    assert_eq!(dung_near(w, at), 1, "SpawnDung at the cow (DungSpawnPoint null) + insideUnitSphere × 0.1");
    assert!(due_at(w, c, Invoke::Livestock(Timer::Dung)).is_some(), "StartDungTimer");
}

#[test]
fn a_strangers_cow_only_re_arms() {
    let mut f = Fight::with(content());
    let c = cow(&mut f, 299.0);
    let w = f.h.sim.world_mut();
    let at = w.get::<Transform>(c).unwrap().position;
    run_timer(w, c, Timer::Dung);
    assert_eq!(dung_near(w, at), 0, "CanDung needs IsLeadable (trustToLead 300)");
    assert!(due_at(w, c, Invoke::Livestock(Timer::Dung)).is_some());
}

/// PersistentTimerSet.Load on a live server's restart: the start list carries the timer, so it fires and re-arms.
#[test]
fn a_restarted_live_server_fires_a_loaded_timer() {
    let mut f = Fight::with(content());
    let c = cow(&mut f, 299.0);
    let w = f.h.sim.world_mut();
    let id = w.get::<crate::entity::Networkable>(c).unwrap().id;
    let now = w.resource::<crate::sim::SimTime>().seconds();
    crate::livestock::dung::start(w, c, now, 2.0);
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(w).0).unwrap();
    let mut h = Harness::with_content(|cfg| cfg.determ.start_follows = true, Content { save: Some(save), ..content() });
    crate::determinism::start::install_free(h.sim.world_mut());
    let due = |h: &Harness| {
        let w = h.sim.world();
        due_at(w, w.resource::<crate::entity::NetIndex>().0[&id], Invoke::Livestock(Timer::Dung))
    };
    assert!(due(&h).is_some_and(|at| at < 2.5), "{:?}", due(&h));
    for _ in 0..40 {
        h.advance(std::time::Duration::from_millis(100));
    }
    assert!(due(&h).is_some_and(|at| at > 100.0), "{:?}", due(&h));
}

const CALF: u32 = 1_700_627_756;
const COW: u32 = 1_272_743_192;
const SPECIES: &str = r#"{"LivestockSpecies:Cow.Species": {"AdultFemale": "assets/rust.ai/agents/cow/cow.prefab",
    "AdultMale": "assets/rust.ai/agents/bull/bull.prefab"}}"#;

/// [`content`] with a female calf (truth 26139947's fields) and the cow's species (livestockspecies.json).
fn grow_content() -> Content {
    let mut files = files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let cow = e.last_mut().unwrap()["fields"].as_object_mut().unwrap();
    cow.insert("Species".into(), json!("LivestockSpecies:Cow.Species"));
    e.push(json!({"prefabID": CALF, "path": "assets/rust.ai/agents/calf/calf.prefab", "type": "Cow",
        "typeChain": ["Cow", "LivestockAnimal", "BaseNPC2", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 450.0, "Age": "Infant", "Form": "Female", "MilkDef": "item:milk",
            "Species": "LivestockSpecies:Cow.Species", "TimeToGrow": 3600.0}}));
    files[1] = Value::Array(e).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.prefabs.livestock_species = crate::truth::livestock_species::from_json(SPECIES).unwrap();
    Content { truth, ..Default::default() }
}

/// `WriteAutoSaveSyncVars`: female, `name`, `genes`; no partner, leader or home.
fn sync_vars(name: &str, genes: i32) -> Vec<u8> {
    let mut b = vec![0u8; 9];
    b.extend((name.len() as u32).to_le_bytes());
    b.extend(name.as_bytes());
    b.extend([0u8; 16]);
    b.extend(genes.to_le_bytes());
    b.extend(0i32.to_le_bytes());
    b
}

#[test]
fn an_infants_age_timer_grows_it_into_its_species_adult() {
    let mut f = Fight::with(grow_content());
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let w = f.h.sim.world_mut();
    let calf = crate::entity::spawn::spawn_prefab(w, CALF, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, calf);
    {
        let mut r = w.get_mut::<Restored>(calf).unwrap();
        r.0.base_entity.get_or_insert_with(Default::default).sync_vars = Some(sync_vars("Daisy", 0x1234));
        let l = r.0.livestock_animal.get_or_insert_with(Default::default);
        l.needs = vec![LivestockNeed { need_value: 0.25, need_tick: 0.0 }, LivestockNeed { need_value: 0.5, need_tick: 0.0 }];
        l.breeding_paused = true;
        l.curious = true;
    }
    crate::combat::health_port::set_health(w, calf, 225.0);
    run_timer(w, calf, Timer::Age);
    assert!(!crate::entity::is_valid(w, Some(calf)), "ReplaceWith kills the infant");
    let cow_id = w.resource::<crate::truth::Prefabs>().runtime_id(COW);
    let mut q = w.query::<(Entity, &crate::entity::Networkable, &Transform)>();
    let grown: Vec<Entity> = q.iter(w).filter(|(_, n, t)| n.prefab_id == cow_id && t.position == at).map(|(e, _, _)| e).collect();
    let [cow] = grown[..] else { panic!("one cow (AdultFor(female)) at the calf's pose: {grown:?}") };
    let bytes = crate::entity::sync_vars::bytes(w, cow).unwrap().to_vec();
    assert_eq!(&bytes[13..18], b"Daisy", "AnimalName");
    assert_eq!(crate::livestock::sync::of(w, cow).genes, 0x1234, "Genes");
    let l = w.get::<Restored>(cow).unwrap().0.livestock_animal.as_deref().unwrap();
    assert_eq!(l.needs.iter().map(|n| n.need_value).collect::<Vec<_>>()[..2], [0.25, 0.5], "needs");
    assert!(l.breeding_paused && l.curious && l.decay_started, "TransferConditionTo, IsCurious, DecayStarted");
    assert_eq!(crate::combat::health_port::get_health(w, cow), 150.0, "MaxHealth 300 × healthFraction 0.5");
    assert!(due_at(w, cow, Invoke::Livestock(Timer::Age)).is_some(), "RestartLifespanForGenes on the adult");
}

#[test]
fn an_adults_age_timer_is_old_age() {
    let mut f = Fight::with(content());
    let c = cow(&mut f, 0.0);
    let w = f.h.sim.world_mut();
    run_timer(w, c, Timer::Age);
    assert!(w.get::<Combat>(c).is_none_or(|c| c.dead), "DieOfOldAge → Die()");
}

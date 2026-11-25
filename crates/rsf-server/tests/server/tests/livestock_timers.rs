//! The dung and age `PersistentTimer` `Fire`s (`crate::livestock::{dung, age}`), run directly: no
//! regress window lasts a timer. A trusted, fed cow drops dung and re-arms; a stranger's only
//! re-arms; an adult's age timer kills it (DieOfOldAge).

use bevy_ecs::prelude::{Entity, World};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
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
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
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

#[test]
fn an_adults_age_timer_is_old_age() {
    let mut f = Fight::with(content());
    let c = cow(&mut f, 0.0);
    let w = f.h.sim.world_mut();
    run_timer(w, c, Timer::Age);
    assert!(w.get::<Combat>(c).is_none_or(|c| c.dead), "DieOfOldAge → Die()");
}

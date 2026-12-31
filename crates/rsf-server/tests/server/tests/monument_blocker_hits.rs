//! A player's melee hits on a monument blocker (`MonumentBlocker.OnAttacked`).

use serde_json::{Value, json};

use super::gather::{notes, player_in};
use super::harness::Harness;
use crate::entity::{NetId, NetIndex};
use crate::gather::resource::Resource;
use crate::math::Vec3;
use crate::sim::Content;
use crate::testing::synthetic::ORE;
use crate::testing::synthetic_truth_files;

const BLOCKER: u32 = 0x7300_0101;
const STONES: i32 = -2_099_697_608;

/// The stone ore's prefab as a blocker of 750 health holding 50 stones: one per 15 damage.
fn content() -> Content {
    let mut files = synthetic_truth_files();
    let i = files.iter().position(|f| f.contains("\"ResourceDispenser\"")).unwrap();
    let mut components: Value = serde_json::from_str(&files[i]).unwrap();
    let list = components["prefabs"].as_array_mut().unwrap();
    let mut blocker = list.iter().find(|p| p["prefabID"] == json!(ORE)).unwrap().clone();
    blocker["prefabID"] = json!(BLOCKER);
    for c in blocker["components"].as_array_mut().unwrap() {
        if c["$type"] == json!("ResourceDispenser") {
            c["containedItems"][0]["amount"] = json!(50.0);
        }
    }
    list.push(blocker);
    files[i] = components.to_string();
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    entities.push(json!({"prefabID": BLOCKER, "path": "assets/test/blocker.prefab", "type": "MonumentBlocker",
        "typeChain": ["MonumentBlocker", "StagedResourceEntity", "ResourceEntity", "BaseEntity"],
        "fields": {"startHealth": 750.0, "DecayPerMinuteTick": 1.0, "DecayGracePeriodMinutes": 1440.0}}));
    files[1] = Value::Array(entities).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

#[test]
fn a_rock_does_its_full_damage_and_is_paid_per_whole_item() {
    let mut p = player_in(Harness::with_content(|_| {}, content()));
    let id = p.spawn(BLOCKER, Vec3::new(1.0, 0.0, 0.0));
    let given: Vec<_> = (0..3)
        .map(|_| {
            let out = p.swing(id, rsf_physics::v3(-0.4, 0.8, 0.0));
            p.wait(1.4);
            notes(&out)
        })
        .collect();
    let w = p.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    assert_eq!(w.get::<Resource>(e).unwrap().health, 720.0, "three hits of 10");
    assert_eq!(given, [vec![], vec![(STONES, 1)], vec![(STONES, 1)]], "10, 20 and 15 damage unpaid");
    assert_eq!(crate::monument_blocker::health_sync(w, e), Some(720.0));
}

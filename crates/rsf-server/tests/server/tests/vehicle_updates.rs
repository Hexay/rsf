//! A vehicle's own update invoke on a replay takes vanilla's recorded `DoTick` draws.

use std::time::Duration;

use serde_json::{Value, json};

use super::damage_fixture::truth_files;
use super::fishing::recorded_call;
use super::harness::Harness;
use crate::entity::Networkable;
use crate::math::Vec3;
use crate::sim::Content;

const HELI: u32 = 0x7300_0011;
const TICK: &str = "DoTick/PlayerHelicopter.UpdateNetwork";

fn content() -> Content {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["PlayerHelicopter", "BaseHelicopter", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"];
    list.push(json!({
        "prefabID": HELI, "path": "assets/test/heli.prefab", "type": chain[0], "typeChain": chain,
        "fields": { "rigidBody": "Rigidbody:heli", "startHealth": 300.0 }, "flags": 0
    }));
    files[1] = Value::Array(list).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

#[test]
fn a_replayed_helicopter_updates_on_vanillas_jitter() {
    let mut h = Harness::with_content(|_| {}, content());
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::create_prefab(w, HELI, Vec3::new(5.0, 50.0, 5.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    let id = w.get::<Networkable>(e).unwrap().id.0;
    let (call, _) = recorded_call(1);
    w.insert_resource(crate::rand::Draws::tagged([(TICK.to_owned(), vec![call])].into(), &[(TICK.to_owned(), vec![id])].into()));
    crate::lifecycle::server_init(w, e);
    h.advance(Duration::from_millis(150));
    assert!(!h.sim.world().resource::<crate::rand::Draws>().tag_open(id), "the first update ran without its recorded jitter");
}

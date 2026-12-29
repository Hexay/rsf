//! A freshly spawned underwater crate through the client's RPCs (accept-more-v5 on vanilla): tied
//! down by its prefab's flags, freed by the untie timer.

use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, truth_files};
use super::metabolism_fixture::rpc;
use crate::base::flags::RESERVED8;
use crate::deployable::ctx;
use crate::math::Vec3;
use crate::sim::Content;

const CRATE: u32 = 0x7612_0001;

fn content() -> Content {
    let mut files = truth_files();
    let path = "assets/test/crate_underwater_basic.prefab";
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    prefabs.push(json!({"prefabID": CRATE, "path": path, "type": "FreeableLootContainer", "flags": RESERVED8,
        "typeChain": ["FreeableLootContainer", "LootContainer", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 1}}));
    files[1] = Value::Array(prefabs).to_string();
    let half = json!({"x": 0.5, "y": 0.5, "z": 0.5});
    let mut parts: Value = serde_json::from_str(&files[2]).unwrap();
    parts["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": CRATE, "path": path,
        "bounds": {"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": half}, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": []}));
    files[2] = parts.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn send(f: &mut Fight, target: u64, name: &str) {
    let rpc_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == name)).unwrap().0;
    f.h.send(1, rpc(target, rpc_id, Vec::new()));
}

#[test]
fn a_spawned_crate_is_tied_until_the_untie_time_is_up() {
    let mut f = Fight::with(content());
    let at = Vec3::new(f.a_pos.x, f.a_pos.y + 1.0, f.a_pos.z + 1.5);
    let e = spawn(f.h.sim.world_mut(), CRATE, at, None);
    let crate_id = id(f.h.sim.world(), e);
    assert!(ctx::has(f.h.sim.world(), e, RESERVED8), "tied at spawn");
    for (seconds, tied) in [(2.0, true), (5.7, false)] {
        send(&mut f, crate_id, "FreeableLootContainer.RPC_FreeCrateTimer");
        f.wait(seconds);
        send(&mut f, crate_id, "FreeableLootContainer.RPC_FreeCrate");
        f.wait(0.2);
        assert_eq!(ctx::has(f.h.sim.world(), e, RESERVED8), tied, "after {seconds} s");
    }
}

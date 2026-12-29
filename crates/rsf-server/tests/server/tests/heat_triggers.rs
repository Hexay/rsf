//! Heat and comfort of a prefab's triggers (build 26139947's records, trimmed), on as its flag toggles say.

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::{Fight, player};
use super::held_tools::content_with;
use crate::base::flags::{self, BUSY, ON, RESERVED8};
use crate::math::Vec3;
use crate::metabolism::environment::{TemperatureTrigger, current_comfort};

const RUG: u32 = 4_196_580_066;
const HEATER: u32 = 3_077_222_881;
const FIRE: u32 = 0x7710_0001;
const YOUTOOZ: u32 = 0x7710_0002;
/// Its trigger sits below an inactive GameObject (io.table.deployed).
const TABLE: u32 = 0x7710_0003;

fn comfort(path: &str, base: f32, min: f32, size: f32, off: Value) -> Value {
    json!({"$type": "TriggerComfort", "$enabled": true, "$inactiveSelf": off, "$interestLayers": 131_072, "$path": path,
        "$position": {"x": 0.0, "y": 0.0, "z": 0.0}, "baseComfort": base, "minComfortRange": min, "triggerSize": size})
}

fn heat(path: &str, temperature: f32, min: f32, size: f32) -> Value {
    json!({"$type": "TriggerTemperature", "$enabled": true, "$inactiveSelf": [], "$interestLayers": 131_072, "$path": path,
        "$position": {"x": 0.0, "y": 0.0, "z": 0.0}, "Temperature": temperature, "minSize": min, "triggerSize": size})
}

fn toggle(flag: &str, nodes: &[&str]) -> Value {
    let calls = |on: bool| -> Value { nodes.iter().map(|n| json!({"type": "GameObject", "method": "SetActive", "path": n, "bool": on})).collect() };
    json!({"$type": "EntityFlag_Toggle", "$path": "", "flag": flag, "flagCheck": "All", "notFlag": "0", "runServerside": true,
        "$onFlagEnabled": calls(true), "$onFlagDisabled": calls(false)})
}

pub fn campfire() -> Vec<Value> {
    vec![heat("enabled/heatSource", 45.0, 0.0, 2.5), comfort("enabled/comfortSource", 0.5, 2.0, 4.0, json!([])), toggle("On", &["enabled"])]
}

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    let heater = vec![
        heat("Server/heatSource", 25.0, 3.0, 4.0),
        comfort("Server/comfortSource", 0.5, 2.0, 4.0, json!([])),
        toggle("Reserved8", &["Server/heatSource", "Server/comfortSource"]),
    ];
    let youtooz = vec![comfort("comfortSource", 0.7, 1.5, 3.0, json!([])), toggle("Busy", &["comfortSource"])];
    for (id, records) in [
        (RUG, vec![comfort("comfortSource", 1.0, 1.0, 2.0, json!([]))]),
        (HEATER, heater),
        (FIRE, campfire()),
        (YOUTOOZ, youtooz),
        (TABLE, vec![comfort("ComfortTrigger", 1.0, 2.5, 4.0, json!(["ComfortTrigger"]))]),
    ] {
        let path = format!("assets/test/heat{id:x}.prefab");
        let bounds = json!({"center": {"x": 0.0, "y": 0.1, "z": 0.0}, "extents": {"x": 0.5, "y": 0.1, "z": 0.5}});
        components.push(json!({"prefabID": id, "path": path, "bounds": bounds, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": records}));
        entities.push(json!({"prefabID": id, "path": path, "type": "DecayEntity", "typeChain": ["DecayEntity", "BaseCombatEntity", "BaseEntity"],
            "flags": 0, "fields": {"startHealth": 100.0}}));
    }
}

/// `prefab` half a metre from player B.
fn beside(prefab: u32) -> (Fight, Entity, Entity) {
    let mut f = Fight::with(content_with(add_prefabs));
    let at = Vec3::new(f.b_pos.x + 0.5, f.b_pos.y, f.b_pos.z);
    let e = spawn(f.h.sim.world_mut(), prefab, at, None);
    let b = player(&f.h, 2);
    (f, e, b)
}

fn comforted(f: &mut Fight, b: Entity) -> bool {
    current_comfort(f.h.sim.world_mut(), b) > 0.0
}

#[test]
fn a_rug_comforts_without_any_flag() {
    let (mut f, _, b) = beside(RUG);
    assert!(comforted(&mut f, b));
}

#[test]
fn an_electric_heater_follows_its_power_not_on() {
    let (mut f, e, b) = beside(HEATER);
    let heats = |f: &Fight| f.h.sim.world().get::<TemperatureTrigger>(e).unwrap().on;
    assert_eq!((heats(&f), comforted(&mut f, b)), (false, false), "no power");
    flags::set(f.h.sim.world_mut(), e, ON, true);
    assert_eq!((heats(&f), comforted(&mut f, b)), (false, false), "On is not its flag");
    flags::set(f.h.sim.world_mut(), e, RESERVED8, true);
    assert_eq!((heats(&f), comforted(&mut f, b)), (true, true), "powered");
    flags::set(f.h.sim.world_mut(), e, RESERVED8, false);
    assert_eq!((heats(&f), comforted(&mut f, b)), (false, false), "power lost");
}

#[test]
fn a_fire_and_a_figure_follow_the_flag_their_toggle_names() {
    for (prefab, flag) in [(FIRE, ON), (YOUTOOZ, BUSY)] {
        let (mut f, e, b) = beside(prefab);
        assert!(!comforted(&mut f, b), "{flag:#x} off");
        flags::set(f.h.sim.world_mut(), e, flag, true);
        assert!(comforted(&mut f, b), "{flag:#x} on");
    }
}

#[test]
fn a_trigger_inactive_in_its_prefab_stays_off() {
    let (mut f, _, b) = beside(TABLE);
    assert!(!comforted(&mut f, b));
}

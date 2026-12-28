//! Who springs a bear trap or a landmine (`deployable::traps::trigger`), on the prefabs' own trigger boxes.

use std::time::Duration;

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::Harness;
use crate::base::flags::{self, ON, OPEN};
use crate::combat::health_port::get_health;
use crate::entity::player::{Player, flags::SLEEPING};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::sim::Content;

const BEAR_TRAP: u32 = 0x7603_0001;
const LANDMINE: u32 = 0x7603_0002;

fn trigger(ty: &str, center: Value, size: Value, layers: i32) -> Value {
    let one = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    let id = json!({"w": 1.0, "x": 0.0, "y": 0.0, "z": 0.0});
    json!({"$type": ty, "$name": "trigger", "$path": "trigger", "$enabled": true, "$inactiveSelf": [], "$interestLayers": layers,
        "$layer": 18, "$lossyScale": one, "$position": center, "$rotation": id,
        "$colliders": [{"$type": "BoxCollider", "center": center, "enabled": true, "isTrigger": true, "lossyScale": one, "rotation": id, "size": size}]})
}

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    let (arm, _) = crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == "BearTrap.RPC_Arm")).unwrap();
    pool["byName"]["rpc_arm"] = json!(arm);
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, chain: &[&str], health: f32| {
        list.push(json!({"prefabID": id, "path": format!("assets/test/{id:x}.prefab"), "type": chain[0], "typeChain": chain,
            "fields": {"startHealth": health}, "flags": 0}));
    };
    add(BEAR_TRAP, &["BearTrap", "BaseTrap", "DecayEntity", "BaseCombatEntity", "BaseEntity"], 200.0);
    add(LANDMINE, &["Landmine", "BaseTrap", "DecayEntity", "BaseCombatEntity", "BaseEntity"], 100.0);
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let one = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    let bounds = json!({"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": one});
    let bear = trigger("BearTrapTrigger", json!({"x": 0.004, "y": 0.196, "z": 0.014}), json!({"x": 0.4, "y": 0.25, "z": 0.4}), 133_120);
    let mine = trigger("BaseTrapTrigger", json!({"x": 0.0, "y": 0.308, "z": 0.0}), json!({"x": 0.4, "y": 0.6, "z": 0.4}), 165_888);
    for (id, part) in [(BEAR_TRAP, bear), (LANDMINE, mine)] {
        let own = json!({"prefabID": id, "path": format!("assets/test/{id:x}.prefab"), "bounds": bounds, "$rootScale": one, "components": [part]});
        comps["prefabs"].as_array_mut().unwrap().push(own);
    }
    files[2] = comps.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// An awake player and a `prefab` trap `away` m from it.
fn setup(prefab: u32, away: f32) -> (Harness, Entity, Entity) {
    let mut h = Harness::with_content(|_| {}, content());
    h.join(1, 7);
    let p = player(&h, 1);
    let at = h.sim.world().get::<Transform>(p).unwrap().position;
    h.wake(1, at);
    let e = spawn(&mut h, prefab, Vec3::new(at.x + away, at.y, at.z));
    (h, p, e)
}

fn spawn(h: &mut Harness, prefab: u32, at: Vec3) -> Entity {
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

fn frames(h: &mut Harness, seconds: f32) {
    for _ in 0..(seconds / 0.02) as usize {
        h.advance(Duration::from_millis(20));
    }
}

fn stand_on(h: &mut Harness, p: Entity, trap: Entity, away: f32) {
    let w = h.sim.world_mut();
    let at = w.get::<Transform>(trap).unwrap().position;
    crate::entity::antihack::teleport(w, p, Vec3::new(at.x + away, at.y, at.z));
}

fn has(h: &Harness, e: Entity, flag: i32) -> bool {
    flags::has(h.sim.world(), e, flag)
}

#[test]
fn a_bear_trap_bites_who_steps_in_and_stays_sprung_until_armed() {
    let (mut h, p, e) = setup(BEAR_TRAP, 0.0);
    assert!(has(&h, e, ON), "armed at ServerInit");
    let before = get_health(h.sim.world(), p);
    frames(&mut h, 0.3);
    assert!(!has(&h, e, ON), "sprung");
    let bitten = get_health(h.sim.world(), p);
    assert!(bitten < before, "{before} -> {bitten}");
    assert_eq!(get_health(h.sim.world(), e), 175.0, "its own 25");

    assert!(crate::deployable::scenario_rpc(h.sim.world_mut(), e, "RPC_Arm", p, &[]));
    frames(&mut h, 0.3);
    assert!(has(&h, e, ON), "who is still inside doesn't enter again");
    stand_on(&mut h, p, e, 3.0);
    frames(&mut h, 0.3);
    assert!(has(&h, e, ON));
    stand_on(&mut h, p, e, 0.0);
    frames(&mut h, 0.3);
    assert!(!has(&h, e, ON), "stepped in again");
}

#[test]
fn a_sleeper_does_not_spring_a_bear_trap() {
    let (mut h, p, e) = setup(BEAR_TRAP, 3.0);
    h.sim.world_mut().get_mut::<Player>(p).unwrap().set(SLEEPING, true);
    stand_on(&mut h, p, e, 0.0);
    frames(&mut h, 0.3);
    assert!(has(&h, e, ON));
}

#[test]
fn a_landmine_goes_off_once_its_victim_steps_off() {
    let (mut h, p, e) = setup(LANDMINE, 3.0);
    let id = h.sim.world().get::<Networkable>(e).unwrap().id;
    frames(&mut h, 1.7);
    assert!(has(&h, e, ON), "armed 1.5 s after it was placed");
    stand_on(&mut h, p, e, 0.0);
    frames(&mut h, 0.3);
    assert!(has(&h, e, OPEN), "triggered");
    stand_on(&mut h, p, e, 3.0);
    frames(&mut h, 0.3);
    assert!(!h.sim.world().resource::<crate::entity::NetIndex>().0.contains_key(&id), "exploded");
}

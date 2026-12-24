//! The order a wolf's state entry queues its invokes in (`crate::animal::brain`'s predator host).

use bevy_ecs::prelude::Entity;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use crate::clocks::pins::Tick;
use crate::entity::invoke_handler::InvokeHandler;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::persist::clocks::LoadedAt;
use crate::sim::Content;

const WOLF: u32 = 2_288_788_453;
const CLOSURE: &str = "<>c__DisplayClass1_1.<OnStateEnter>b__0";
const PLAY_SERVER_TICK: &str = "RootMotionPlayer.PlayServerTick";
const FRAME: f32 = 0.05;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": WOLF, "path": "assets/rust.ai/agents/wolf/wolf2.prefab", "type": "Wolf2",
        "typeChain": ["Wolf2", "BaseNPC2", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": WOLF, "components": [],
        "bounds": {"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.5, "y": 0.5, "z": 1.0}}}));
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn wolf(f: &mut Fight, dx: f32) -> (Entity, u64) {
    let at = Vec3::new(f.a_pos.x + dx, f.a_pos.y, f.a_pos.z);
    let w = f.h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, WOLF, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    (e, w.get::<Networkable>(e).unwrap().id.0)
}

/// Wolf `e` enters Bark at player A in the next frame, whose FSM pass skips it (without a navmesh it would leave again).
fn bark_next_frame(f: &mut Fight, e: Entity, id: u64) {
    let target = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let target = w.get::<Networkable>(target).unwrap().id.0;
    let at = w.get::<Transform>(e).unwrap().position;
    let now = crate::clocks::vanilla::time(w) as f32;
    let tick = |v: Value| serde_json::from_value::<Tick>(v).unwrap();
    let entry = tick(json!({"tt": now.to_bits(), "state": "Bark", "s0": [1, 2, 3, 4],
        "pos": [at.x.to_bits(), at.y.to_bits(), at.z.to_bits()], "other": target}));
    let mut pins = SpawnPins::default();
    pins.clocks.gen2_state.insert(id.to_string(), [entry].into());
    pins.clocks.fsm_skip.insert(id.to_string(), [tick(json!({"tt": (now + FRAME).to_bits()}))].into());
    w.insert_resource(pins);
    w.insert_resource(LoadedAt { time: now, real: now });
    w.insert_resource(InvokeHandler::default());
    crate::animal::brain::init(w);
}

/// IL of State_Bark.OnStateEnter (State_Howl's too): the ally loop's `Invoke`, then
/// `base.OnStateEnter`, whose clip's `PlayServer` calls `InvokeRepeating`.
#[test]
fn a_barking_wolf_queues_its_ally_closure_before_its_clip() {
    let mut f = Fight::with(content());
    let prefabs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/prefabs-26139947.jsonl");
    let w = f.h.sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().ai.prefabs = Some(prefabs.into());
    crate::animal::brain::init(w);
    let (e, id) = wolf(&mut f, 4.0);
    wolf(&mut f, 6.0);
    f.wait(FRAME); // each senses the other: an initial ally
    bark_next_frame(&mut f, e, id);
    f.wait(FRAME);

    let h = f.h.sim.world().resource::<InvokeHandler>();
    let listed = h.listed_all().map(|(a, _)| a);
    let mine: Vec<_> = listed
        .chain(h.queued().iter().copied())
        .filter(|a| a.key.sender == e.into() && [CLOSURE, PLAY_SERVER_TICK].contains(&a.key.method))
        .map(|a| a.key.method)
        .collect();
    assert_eq!(mine, [CLOSURE, PLAY_SERVER_TICK]);
}

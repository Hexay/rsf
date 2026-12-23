//! `AIPoint` claims of live brains through lockstep's `InvokeHandler`: a scientist whose
//! `SetDestination` to its roam point fails holds the point for 600 s, by the point's own
//! `ClearUsed` invoke.

use std::sync::Arc;

use rsf_npc::design::{AiState, Container, Design};
use rsf_npc::event::Event;
use rsf_npc::nav::NavParams;
use rsf_npc::prefab::NpcPrefab;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{AIEventData, BaseEntity, BaseNetworkable, BasePlayer, Entity as ProtoEntity, TimerAIEventData};
use rsf_proto::generated::unityengine::Vector3;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use crate::entity::Networkable;
use crate::entity::invoke_handler::InvokeHandler;
use crate::entity::invoke_sender::Sender;
use crate::npc::brain::data::{MovePoint, NpcClass, NpcData, Zone, handle};
use crate::npc::brain::{CLEAR_USED, NpcAi};
use crate::sim::Content;

const SCIENTIST: u32 = 4_000_000_001;
const FIRST: u64 = 900_000;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": SCIENTIST, "path": "assets/test/scientist.prefab", "type": "ScientistNPC",
        "typeChain": ["ScientistNPC", "HumanNPC", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 150.0}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// Idle for half a second, then Roam for good.
fn design() -> Design {
    let timer = AIEventData {
        trigger_state_container: 1,
        timer_data: Some(Box::new(TimerAIEventData { duration: 0.5, duration_max: 0.5 })),
        ..Default::default()
    };
    let container = |id, state, events| Container { id, state: Some(state), input_memory_slot: 0, events };
    Design {
        containers: vec![container(0, AiState::Idle, vec![Event::from_proto(&timer).unwrap()]), container(1, AiState::Roam, Vec::new())],
        ..Default::default()
    }
}

/// Without an agent every `SetDestination` fails.
fn class() -> NpcClass {
    let prefab = NpcPrefab {
        path: String::new(),
        prefab_id: SCIENTIST,
        ty: "ScientistNPC".into(),
        brain_type: "ScientistBrain".into(),
        designs: Vec::new(),
        senses: Default::default(),
        nav: NavParams { max_roam_distance_from_home: -1.0, best_roam_point_max_distance: 20.0, ..Default::default() },
        navigator: Default::default(),
        agent: None,
        can_be_blinded: false,
        allowed_to_sleep: false,
        heal_below: 0.0,
        heal_chance: 0.0,
        attack_range_multiplier: 1.0,
        movement_tick_start_delay: 0.0,
        speed: 1.0,
        acceleration: 1.0,
        turn_speed: 1.0,
    };
    NpcClass { prefab, design: design(), path: Default::default() }
}

fn scientist(f: &mut Fight, group: u32, id: u64) {
    let p = f.a_pos;
    let w = f.h.sim.world_mut();
    let msg = ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(id), group, prefab_id: SCIENTIST })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x: p.x + 2.0, y: p.y, z: p.z }, ..Default::default() })),
        base_player: Some(Box::new(BasePlayer { userid: id, ..Default::default() })),
        ..Default::default()
    };
    crate::npc::spawn::spawn(w, id, SCIENTIST, msg, None);
}

/// The points with a pending `ClearUsed`, in list order, and when each is due.
fn pending(f: &Fight) -> Vec<(u64, f32)> {
    let rows = f.h.sim.world().resource::<InvokeHandler>().listed_all();
    rows.filter(|(a, _)| a.key.method == CLEAR_USED)
        .map(|(a, due)| match a.key.sender {
            Sender::AiPoint { point, parent: None } => (point, due),
            s => panic!("{s:?}"),
        })
        .collect()
}

#[test]
fn a_failed_roam_holds_its_point_for_600_s() {
    let mut f = Fight::with(content());
    let p = f.a_pos;
    let at = |x: f32| MovePoint { pos: [p.x + x, p.y, p.z], radius: 1.0, active: true, ..Default::default() };
    let zone = Zone { position: [p.x, p.y, p.z], center: [p.x, p.y, p.z], extents: [50.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], move_points: vec![at(7.0), at(-3.0)], ..Default::default() };
    let zones = vec![zone.picker(0)];
    let data = NpcData { classes: [(SCIENTIST, Arc::new(class()))].into(), zones: vec![zone], ..Default::default() };
    let group = f.h.sim.world().get::<Networkable>(player(&f.h, 1)).unwrap().group.unwrap();
    let w = f.h.sim.world_mut();
    w.insert_resource(NpcAi { data, nav: None, ind: Vec::new(), used: Default::default(), zones });
    w.insert_resource(InvokeHandler::default());

    scientist(&mut f, group, FIRST);
    f.wait(2.0);
    let first = pending(&f);
    assert_eq!(first.len(), 1, "{first:?}");
    let now = crate::determinism::start::time(f.h.sim.world());
    assert!((598.0..600.0).contains(&(first[0].1 - now)), "due {} at {now}", first[0].1);

    scientist(&mut f, group, FIRST + 1);
    f.wait(2.0);
    let both = pending(&f);
    assert_eq!(both.len(), 2, "{both:?}");
    assert_eq!(both[0], first[0], "registered first, listed first");
    let points = [handle(0, false, 0), handle(0, false, 1)];
    assert!(points.contains(&both[0].0) && points.contains(&both[1].0) && both[0].0 != both[1].0, "the second takes the free point: {both:?}");

    f.wait(both[1].1 - now);
    assert_eq!(pending(&f), [], "ClearUsed ran once for each");
    scientist(&mut f, group, FIRST + 2);
    f.wait(2.0);
    assert_eq!(pending(&f).iter().map(|r| r.0).collect::<Vec<_>>(), [first[0].0], "the better point is free again");
    scientist(&mut f, group, FIRST + 3);
    f.wait(2.0);
    assert_eq!(pending(&f).iter().map(|r| r.0).collect::<Vec<_>>(), both.iter().map(|r| r.0).collect::<Vec<_>>(), "as the other one is");
}

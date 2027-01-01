//! `AIPoint` claims of live brains through lockstep's `InvokeHandler`: how long a scientist without
//! an agent holds a roam (600 s), dismount cover (10 s) or chase (5 s) point, by the point's own
//! `ClearUsed` invoke, in a map zone and in one that rides an entity.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_npc::design::{AiState, Container, Design};
use rsf_npc::event::Event;
use rsf_npc::nav::NavParams;
use rsf_npc::prefab::NpcPrefab;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{AIEventData, BaseEntity, BaseNetworkable, BasePlayer, Entity as ProtoEntity, TimerAIEventData};
use rsf_proto::generated::unityengine::Vector3;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use crate::entity::invoke_handler::InvokeHandler;
use crate::entity::invoke_sender::Sender;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::npc::brain::data::{CoverPoint, MovePoint, NpcClass, NpcData, Zone, handle};
use crate::npc::brain::events_api::{init_deployed, recall};
use crate::npc::brain::overrides::set_virtual_info_zone;
use crate::npc::brain::{CLEAR_USED, NpcAi};
use crate::sim::Content;
use crate::truth::Prefabs;

const SCIENTIST: u32 = 4_000_000_001;
const SCIENTIST_CORPSE: &str = "assets/prefabs/npc/scientist/scientist_corpse.prefab";
const FIRST: u64 = 900_000;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": SCIENTIST, "path": "assets/test/scientist.prefab", "type": "ScientistNPC",
        "typeChain": ["ScientistNPC", "HumanNPC", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 150.0}}));
    e.push(json!({"prefabID": SCIENTIST + 1, "path": SCIENTIST_CORPSE, "type": "NPCPlayerCorpse",
        "typeChain": ["NPCPlayerCorpse", "PlayerCorpse", "LootableCorpse", "BaseCorpse", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// Idle for half a second, then `then` for good; 6 is `init_deployed`'s Chase.
fn design(then: AiState) -> Design {
    let timer = AIEventData {
        trigger_state_container: 1,
        timer_data: Some(Box::new(TimerAIEventData { duration: 0.5, duration_max: 0.5 })),
        ..Default::default()
    };
    let container = |id, state, events| Container { id, state: Some(state), input_memory_slot: 0, events };
    Design {
        containers: vec![
            container(0, AiState::Idle, vec![Event::from_proto(&timer).unwrap()]),
            container(1, then, Vec::new()),
            container(6, AiState::Chase, Vec::new()),
        ],
        ..Default::default()
    }
}

/// Without an agent every `SetDestination` fails.
fn class(then: AiState) -> NpcClass {
    let prefab = NpcPrefab {
        path: String::new(),
        prefab_id: SCIENTIST,
        ty: "ScientistNPC".into(),
        brain_type: "ScientistBrain".into(),
        designs: Vec::new(),
        senses: Default::default(),
        nav: NavParams { max_roam_distance_from_home: -1.0, best_roam_point_max_distance: 20.0, best_movement_point_max_distance: 20.0, ..Default::default() },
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
    NpcClass { prefab, design: design(then), path: Default::default() }
}

/// A fight on lockstep's handler whose scientists go to `then`, with a zone of two move points; and
/// its network group (the players time out in a long wait).
fn fight(then: AiState) -> (Fight, u32) {
    let mut f = Fight::with(content());
    let p = f.a_pos;
    let at = |x: f32| MovePoint { pos: [p.x + x, p.y, p.z], radius: 1.0, active: true, ..Default::default() };
    let zone = Zone { position: [p.x, p.y, p.z], center: [p.x, p.y, p.z], extents: [50.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], move_points: vec![at(7.0), at(-3.0)], ..Default::default() };
    let zones = vec![zone.picker(0)];
    let data = NpcData { classes: [(SCIENTIST, Arc::new(class(then)))].into(), zones: vec![zone], ..Default::default() };
    let w = f.h.sim.world_mut();
    w.insert_resource(NpcAi { data, nav: None, ind: Vec::new(), used: Default::default(), zones });
    w.insert_resource(InvokeHandler::default());
    let group = f.h.sim.world().get::<Networkable>(player(&f.h, 1)).unwrap().group.unwrap();
    (f, group)
}

fn scientist(f: &mut Fight, group: u32, id: u64) -> Entity {
    let p = f.a_pos;
    let w = f.h.sim.world_mut();
    let msg = ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(id), group, prefab_id: SCIENTIST })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x: p.x + 2.0, y: p.y, z: p.z }, ..Default::default() })),
        base_player: Some(Box::new(BasePlayer { userid: id, ..Default::default() })),
        ..Default::default()
    };
    crate::npc::spawn::spawn(w, id, SCIENTIST, msg, None);
    w.resource::<NetIndex>().0[&NetId(id)]
}

/// The pending `ClearUsed`s, in list order, and when each is due.
fn claims(f: &Fight) -> Vec<(Sender, f32)> {
    let rows = f.h.sim.world().resource::<InvokeHandler>().listed_all();
    rows.filter(|(a, _)| a.key.method == CLEAR_USED).map(|(a, due)| (a.key.sender, due)).collect()
}

/// [`claims`], all of them on map points.
fn pending(f: &Fight) -> Vec<(u64, f32)> {
    let point = |(sender, due)| match sender {
        Sender::AiPoint { point, parent: None } => (point, due),
        s => panic!("{s:?}"),
    };
    claims(f).into_iter().map(point).collect()
}

fn now(f: &Fight) -> f32 {
    crate::determinism::start::time(f.h.sim.world())
}

/// `KillSelf` is `entity.Kill()`, no death: nothing is left of it.
#[test]
fn a_scientist_its_own_brain_kills_leaves_no_corpse() {
    let (mut f, group) = fight(AiState::KillSelf);
    assert!(f.h.sim.world().resource::<Prefabs>().id_of(SCIENTIST_CORPSE).is_some(), "a death would leave one");
    let others = |f: &Fight| f.h.sim.world().resource::<NetIndex>().0.len();
    let before = others(&f);
    let npc = scientist(&mut f, group, FIRST);
    assert_eq!(others(&f), before + 1);
    f.wait(2.0);
    assert!(f.h.sim.world().get_entity(npc).is_err());
    assert_eq!(others(&f), before);
}

#[test]
fn a_failed_roam_holds_its_point_for_600_s() {
    let (mut f, group) = fight(AiState::Roam);
    scientist(&mut f, group, FIRST);
    f.wait(2.0);
    let first = pending(&f);
    assert_eq!(first.len(), 1, "{first:?}");
    let t = now(&f);
    assert!((598.0..600.0).contains(&(first[0].1 - t)), "due {} at {t}", first[0].1);

    scientist(&mut f, group, FIRST + 1);
    f.wait(2.0);
    let both = pending(&f);
    assert_eq!(both.len(), 2, "{both:?}");
    assert_eq!(both[0], first[0], "registered first, listed first");
    let points = [handle(0, false, 0), handle(0, false, 1)];
    assert!(points.contains(&both[0].0) && points.contains(&both[1].0) && both[0].0 != both[1].0, "the second takes the free point: {both:?}");

    f.wait(both[1].1 - t);
    assert_eq!(pending(&f), [], "ClearUsed ran once for each");
    scientist(&mut f, group, FIRST + 2);
    f.wait(2.0);
    assert_eq!(pending(&f).iter().map(|r| r.0).collect::<Vec<_>>(), [first[0].0], "the better point is free again");
    scientist(&mut f, group, FIRST + 3);
    f.wait(2.0);
    assert_eq!(pending(&f).iter().map(|r| r.0).collect::<Vec<_>>(), both.iter().map(|r| r.0).collect::<Vec<_>>(), "as the other one is");
}

/// Two cover points 30 and 40 m from a scientist that stands at `x`, facing it.
fn covers(x: f32, y: f32, z: f32) -> Vec<CoverPoint> {
    [30.0, 40.0].map(|d| CoverPoint { pos: [x + d, y, z], forward: [-1.0, 0.0, 0.0], cover_dot: 0.5, gone: false }).into()
}

#[test]
fn a_dismounted_scientist_holds_its_cover_for_10_s() {
    let (mut f, group) = fight(AiState::Dismounted);
    let p = f.a_pos;
    let mut ai = f.h.sim.world_mut().resource_mut::<NpcAi>();
    ai.data.zones[0].cover_points = covers(p.x + 2.0, p.y, p.z);
    ai.zones = vec![ai.data.zones[0].picker(0)];

    scientist(&mut f, group, FIRST);
    f.wait(2.0);
    let first = pending(&f);
    assert_eq!(first.iter().map(|r| r.0).collect::<Vec<_>>(), [handle(0, true, 0)]);
    let left = first[0].1 - now(&f);
    assert!((8.0..10.0).contains(&left), "{left} s left");

    scientist(&mut f, group, FIRST + 1);
    f.wait(2.0);
    assert_eq!(pending(&f).iter().map(|r| r.0).collect::<Vec<_>>(), [handle(0, true, 0), handle(0, true, 1)]);
    f.wait(10.0);
    assert_eq!(pending(&f), []);
    scientist(&mut f, group, FIRST + 2);
    f.wait(2.0);
    assert_eq!(pending(&f).iter().map(|r| r.0).collect::<Vec<_>>(), [handle(0, true, 0)], "free again");
}

#[test]
fn a_chase_renews_its_5_s_claim() {
    let (mut f, group) = fight(AiState::Idle);
    let mut ai = f.h.sim.world_mut().resource_mut::<NpcAi>();
    ai.data.zones[0].move_points.truncate(1);
    ai.zones = vec![ai.data.zones[0].picker(0)];
    let npc = scientist(&mut f, group, FIRST);
    f.wait(0.25);
    let (apc, target) = (f.b(), player(&f.h, 1));
    init_deployed(f.h.sim.world_mut(), npc, apc, target, true);
    f.wait(0.1);
    let first = pending(&f);
    assert_eq!(first.len(), 1, "{first:?}");
    let left = first[0].1 - now(&f);
    assert!((4.8..=5.0).contains(&left), "{left} s left");

    f.wait(1.5);
    f.wait(0.1);
    let later = pending(&f);
    assert_eq!(later.len(), 1, "cancelled and queued anew: {later:?}");
    let left = later[0].1 - now(&f);
    assert!(later[0].1 > first[0].1 && (4.8..=5.0).contains(&left), "{left} s left");

    recall(f.h.sim.world_mut(), npc);
    f.wait(5.5);
    assert_eq!(pending(&f), [], "no longer renewed");
}

#[test]
fn points_that_ride_an_entity_are_claimed_per_parent() {
    let (mut f, group) = fight(AiState::Dismounted);
    let p = f.a_pos;
    let zone = Arc::new(Zone { rotation: [0.0, 0.0, 0.0, 1.0], virtual_: true, cover_points: covers(0.0, 0.0, 0.0), ..Default::default() });
    let mut position = p;
    position.x += 2.0;
    let hulls = [(); 2].map(|_| f.h.sim.world_mut().spawn(Transform { position, ..Default::default() }).id());
    for (i, hull) in [hulls[0], hulls[0], hulls[1]].into_iter().enumerate() {
        let npc = scientist(&mut f, group, FIRST + i as u64);
        set_virtual_info_zone(f.h.sim.world_mut(), npc, hull, zone.clone());
        f.wait(1.5);
    }

    let held = claims(&f);
    let on: Vec<_> = held
        .iter()
        .map(|(s, _)| match *s {
            Sender::AiPoint { point, parent } => (parent.unwrap(), point & 0xffff),
            s => panic!("{s:?}"),
        })
        .collect();
    let [near, far] = [0, 1].map(|i| handle(0, true, i) & 0xffff);
    assert_eq!(on, [(hulls[0], near), (hulls[0], far), (hulls[1], near)]);

    f.h.sim.world_mut().despawn(hulls[0]);
    f.wait(10.5);
    assert_eq!(claims(&f), [], "a gone parent's points leave the list too");
}

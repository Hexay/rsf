//! The Gen2 scientists' turns in the animals' `defaultWorkQueue`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, BasePlayer, Entity as ProtoEntity};
use rsf_proto::generated::unityengine::Vector3;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use crate::entity::{NetId, NetIndex};
use crate::npc::brain::NpcAi;
use crate::npc::brain::data::NpcData;
use crate::npc::sci2::Sci2Poses;
use crate::sim::Content;

const SCIENTIST2: u32 = 4_000_000_002;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": SCIENTIST2, "path": "assets/test/scientist2.prefab", "type": "ScientistNPC2",
        "typeChain": ["ScientistNPC2", "BaseNPC2", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 150.0}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn spawn(f: &mut Fight, id: u64) -> Entity {
    let p = f.a_pos;
    let w = f.h.sim.world_mut();
    let msg = ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(id), group: 0, prefab_id: SCIENTIST2 })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x: p.x + 2.0, y: p.y, z: p.z }, ..Default::default() })),
        base_player: Some(Box::new(BasePlayer { userid: id, ..Default::default() })),
        ..Default::default()
    };
    crate::npc::spawn::spawn(w, id, SCIENTIST2, msg, None);
    w.resource::<NetIndex>().0[&NetId(id)]
}

/// The scientists whose agent ticked in the last frame, in order: vanilla's pass runs its list from the end.
fn last_turns(f: &mut Fight) -> Vec<u64> {
    f.h.sim.world_mut().insert_resource(Sci2Poses::default());
    f.wait(0.5);
    let ticks = &f.h.sim.world().resource::<Sci2Poses>().ticks;
    let last = ticks.last().map(|t| t.0);
    ticks.iter().filter(|t| Some(t.0) == last).map(|t| t.1).collect()
}

/// `ListHashSet.Remove`: the queue's last brain takes a killed one's place.
#[test]
fn a_kill_moves_the_last_scientist_into_its_turn() {
    let mut f = Fight::with(content());
    let w = f.h.sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().ai.npc_live = true;
    w.insert_resource(NpcAi { data: NpcData::default(), nav: None, ind: Vec::new(), used: Default::default(), zones: Vec::new() });
    let first = spawn(&mut f, 900_000);
    spawn(&mut f, 900_001);
    spawn(&mut f, 900_002);
    assert_eq!(last_turns(&mut f), [900_002, 900_001, 900_000]);
    f.h.sim.world_mut().despawn(first);
    assert_eq!(last_turns(&mut f), [900_001, 900_002]);
}

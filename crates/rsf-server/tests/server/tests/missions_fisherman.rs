//! The fisherman's mission through the conversation RPCs, with build 26139947's own data.

use bevy_ecs::prelude::*;
use rsf_net::Payload;
use rsf_proto::generated::protobuf::Missions;
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use crate::entity::Transform;
use crate::entity::player::Player;
use crate::math::Vec3;
use crate::npc::talking::{SERVER_BEGIN_TALKING, SERVER_RESPONSE_PRESSED};
use crate::sim::Content;

const FISHERMAN: u32 = 0x7600_0021;
const TACKLE: u32 = 403_993_643;

fn truth(file: &str) -> Option<String> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/");
    std::fs::read_to_string(format!("{dir}{file}")).ok()
}

fn content() -> Option<Content> {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["NPCMissionProvider", "NPCTalking", "NPCShopKeeper", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"];
    let fields = json!({"startHealth": 100.0, "conversations": ["ConversationData:FishermanConversation"], "conversationResultActions": [], "maxConversationDistance": 5.0});
    list.push(json!({"prefabID": FISHERMAN, "path": "assets/test/fisherman.prefab", "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    let mut parsed = crate::truth::parse(&files).unwrap();
    let mut missions: Value = serde_json::from_str(&truth("missions.json")?).unwrap();
    // no terrain here: the beach generator can't sample, so the mission goes without its point
    for m in missions["missions"].as_array_mut().unwrap() {
        m["positionGenerators"] = json!([]);
    }
    parsed.missions = crate::truth::missions::MissionData::from_json(&missions.to_string(), &parsed.prefabs).unwrap();
    parsed.missions.providers.insert(FISHERMAN, vec![TACKLE]);
    parsed.conversations = crate::truth::conversations::Conversations::from_json(&truth("conversations.json")?).unwrap();
    Some(Content { truth: parsed, physics: Some(crate::physics::Physics::empty()), ..Default::default() })
}

struct Talk {
    h: Harness,
    me: Entity,
    npc: Entity,
}

impl Talk {
    fn new() -> Option<Self> {
        let mut h = Harness::with_content(|_| {}, content()?);
        h.join(1, 7);
        let me = player(&h, 1);
        let pos = h.sim.world().get::<Transform>(me).unwrap().position;
        h.wake(1, pos);
        let npc = spawn(h.sim.world_mut(), FISHERMAN, Vec3::new(pos.x, pos.y, pos.z + 1.0), None);
        h.advance_updates();
        Some(Self { h, me, npc })
    }

    fn rpc(&mut self, id: u32, args: &[u8]) -> usize {
        let entity = self.h.sim.world().get::<crate::entity::Networkable>(self.npc).unwrap().id.0;
        self.h.send(1, rsf_net::RpcMessage { entity, name_id: id, args: args.to_vec() }.encode().unwrap());
        packets(&self.h.advance_updates(), 1).len()
    }

    fn press(&mut self, node: i32, response: i32) {
        let mut args = [node.to_le_bytes(), response.to_le_bytes()].concat();
        args.extend([0; 16]);
        self.rpc(SERVER_RESPONSE_PRESSED, &args);
    }

    fn saved(&self) -> Missions {
        self.h.sim.world().get::<Player>(self.me).unwrap().missions.saved.as_deref().cloned().unwrap()
    }
}

#[test]
fn the_fisherman_assigns_his_mission_once_through_the_conversation() {
    let Some(mut t) = Talk::new() else { return };
    assert_eq!((t.saved().active_mission, t.saved().missions.len()), (-1, 0));
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    t.press(3, 0);
    let saved = t.saved();
    assert_eq!((saved.active_mission, saved.missions.len()), (0, 1));
    assert_eq!((saved.missions[0].mission_id, saved.missions[0].mission_status), (TACKLE, 1));
    assert_eq!(saved.missions[0].instance_data.as_ref().unwrap().objective_statuses.len(), 3);
    t.press(3, 0);
    assert_eq!(t.saved().missions.len(), 1);
}

#[test]
fn abandoning_fails_the_mission_and_starts_its_cooldown() {
    let Some(mut t) = Talk::new() else { return };
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    t.press(3, 0);
    t.h.send(1, rsf_net::ConsoleCommandC2S("player.abandonmission".into()).encode().unwrap());
    t.h.advance_updates();
    assert_eq!((t.saved().active_mission, t.saved().missions[0].mission_status), (-1, 3));
    t.press(3, 0);
    assert_eq!(t.saved().missions[0].mission_status, 3);
}

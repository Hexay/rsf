//! A player beside the fisherman, with build 26139947's own mission and conversation data.

use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, Packet, Payload, RpcMessage};
use rsf_proto::generated::protobuf::Missions;
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use crate::building::pay::get_amount;
use crate::config::ServerConfig;
use crate::entity::Transform;
use crate::entity::player::Player;
use crate::gather::give::{GiveReason, create, give_item};
use crate::math::Vec3;
use crate::npc::talking::{SERVER_BEGIN_TALKING, SERVER_RESPONSE_PRESSED};
use crate::sim::Content;

const FISHERMAN: u32 = 0x7600_0021;
pub const TACKLE: u32 = 403_993_643;
pub const TACKLE_ITEM: i32 = 7_600_001;
pub const PRIZE: i32 = 7_600_002;
/// The dump's rewards and their amounts, under the test's own item ids.
pub const REWARDS: [(i32, &str, i32); 3] = [(7_600_003, "fishingrod.handmade", 1), (7_600_004, "grub", 15), (7_600_005, "harvestingtea", 1)];
pub const WOOD: i32 = 7_600_006;
pub const SCRAP: i32 = 7_600_007;
pub const HUNTER: u32 = 0x7600_0031;
pub const DIVER: u32 = 0x7600_0032;
pub const LUMBERJACK: u32 = 0x7600_0033;
pub const BOAR_HUNT: u32 = 3_096_584_066;
pub const TREASURE: u32 = 3_053_841_364;
pub const FREE_CRATES: u32 = 744_063_769;
pub const LABS: u32 = 1_588_482_280;
pub const HARVEST: u32 = 243_333_461;
/// The NPCs that list missions: prefab, conversation, missions.
const LISTS: [(u32, &str, &[u32]); 3] = [
    (HUNTER, "HunterConversationFull", &[BOAR_HUNT, TREASURE]),
    (DIVER, "DiveMasterConversation", &[FREE_CRATES, LABS]),
    (LUMBERJACK, "LumberjackConversation", &[HARVEST]),
];
pub const TREASURE_BOX: u32 = 0x7600_0041;
pub const CRATE: u32 = 0x7600_0042;
pub const BOOMBOX: u32 = 0x7600_0043;
pub const BOAR: u32 = 0x7600_0044;
pub const BOX: u32 = 0x7600_0022;
const BOX_PATH: &str = "assets/prefabs/missions/entities/tacklebox.prefab";
pub const COMPLETE: u32 = 0x7600_0101;
pub const FAILED: u32 = 0x7600_0102;
pub const START: u32 = 0x7600_0103;
pub const STATES: u32 = 0x7600_0104;

fn out(file: &str) -> Option<String> {
    std::fs::read_to_string(format!("{}/../../out/{file}", env!("CARGO_MANIFEST_DIR"))).ok()
}

fn truth(file: &str) -> Option<String> {
    out(&format!("truth/26139947/{file}"))
}

/// The mission's three rewards as dumped: the staged file until it is installed.
pub fn dumped_rewards() -> Option<Value> {
    let rewards = |json: String| {
        let v: Value = serde_json::from_str(&json).unwrap();
        let m = v["missions"].as_array().unwrap().iter().find(|m| m["$id"] == TACKLE).unwrap().clone();
        Some(m["defaultRewardChoices"].clone()).filter(|c| c[0]["rewards"][0]["Item"].is_object())
    };
    truth("missions.json").and_then(rewards).or_else(|| out("truth-stage/missions-2/missions.json").and_then(rewards))
}

/// `reward`: the test's own item for each of the mission's; `None` leaves them as an old dump's `<depth>`.
pub fn content(reward: Option<i32>) -> Option<Content> {
    content_with(|m| {
        for r in m["defaultRewardChoices"][0]["rewards"].as_array_mut().unwrap() {
            r["Item"] = reward.map_or(json!("<depth>"), |n| json!({"itemDef": "item:test.prize", "amount": n, "isBP": false}));
        }
    })
}

/// `edit` changes the fisherman's mission as dumped, but for its generators: there is no terrain here, so the beach
/// one can't sample and the mission goes without its point.
pub fn content_with(edit: impl FnOnce(&mut Value)) -> Option<Content> {
    content_of(|all| edit(all.iter_mut().find(|m| m["$id"] == TACKLE).unwrap()))
}

/// A mission point generator that takes the one point of [`truth_dir`].
pub fn at_the_point(identifier: &str) -> Value {
    json!([{"identifier": identifier, "positionType": "MissionPoint", "Flags": "EasyMonument", "ExclusionFlags": "0",
        "relativeTo": "Provider", "minDistForMovePoint": 0.0, "maxDistForMovePoint": 150.0}])
}

/// A truth folder whose map has one mission point, a metre from where a test's player stands.
pub struct TruthDir(pub PathBuf);

impl Drop for TruthDir {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn truth_dir(name: &str) -> Option<TruthDir> {
    let t = Talk::new(None)?;
    let at = t.h.sim.world().get::<Transform>(t.me).unwrap().position;
    let dir = std::env::temp_dir().join(format!("rsf-mission-points-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let points = json!({"missionPoints": [{"flags": 1, "owner": "", "position": bits([at.x, at.y, at.z - 1.0])}]});
    std::fs::write(dir.join(format!("missionpoints.{}.{}.json", super::harness::SIZE, super::harness::SEED)), points.to_string()).unwrap();
    Some(TruthDir(dir))
}

pub fn bits<const N: usize>(v: [f32; N]) -> Vec<String> {
    v.map(|v| format!("{:08x}", v.to_bits())).to_vec()
}

/// `edit` changes the dumped missions, their generators left out.
pub fn content_of(edit: impl FnOnce(&mut Vec<Value>)) -> Option<Content> {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    let names = [("client_missioncomplete", COMPLETE), ("client_receivemissionfailed", FAILED), ("client_startconversation", START)];
    for (k, v) in names.into_iter().chain([("client_receivemissionstatesforprovider", STATES)]) {
        pool["byName"][k] = json!(v);
    }
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["NPCMissionProvider", "NPCTalking", "NPCShopKeeper", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"];
    let fields = json!({"startHealth": 100.0, "conversations": ["ConversationData:FishermanConversation"], "conversationResultActions": [], "maxConversationDistance": 5.0});
    list.push(json!({"prefabID": FISHERMAN, "path": "assets/test/fisherman.prefab", "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    for (id, conversation, _) in LISTS {
        let chain = [&["NPCSimpleMissionProvider"], &chain[1..]].concat();
        let fields = json!({"startHealth": 100.0, "conversations": [format!("ConversationData:{conversation}")], "conversationResultActions": [], "maxConversationDistance": 5.0});
        list.push(json!({"prefabID": id, "path": format!("assets/test/{conversation}.prefab").to_lowercase(), "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    }
    let chain = ["WhitelistLootContainer", "LootContainer", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let fields = json!({"startHealth": 250.0, "inventorySlots": 6, "isLootable": true, "panelName": "genericsmall"});
    let boxes = [(BOX, BOX_PATH, chain[0], 0), (TREASURE_BOX, "assets/prefabs/missions/entities/missionlootbox_basic.prefab", chain[0], 0),
        (CRATE, "assets/test/crate_underwater_basic.prefab", "FreeableLootContainer", crate::base::flags::RESERVED8),
        (BOOMBOX, "assets/test/boombox.static.prefab", "DeployableBoomBox", 0), (BOAR, "assets/rust.ai/agents/boar/boar.prefab", "BaseCombatEntity", 0)];
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let bounds = json!({"center": {"x": 0.0, "y": 0.6, "z": 0.0}, "extents": {"x": 0.4, "y": 0.6, "z": 0.4}});
    for (id, path, class, flags) in boxes {
        let base = match class {
            "BaseCombatEntity" => 5,
            "DeployableBoomBox" => 2,
            _ => 1,
        };
        let chain = if base == 5 { vec![class, "BaseEntity"] } else { [&[class], &chain[base..]].concat() };
        list.push(json!({"prefabID": id, "path": path, "type": class, "typeChain": chain, "fields": fields, "flags": flags}));
        comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": id, "components": [], "bounds": bounds}));
    }
    files[1] = Value::Array(list).to_string();
    files[2] = comps.to_string();
    let table = json!({"$name": "TackleSpawn", "$type": "LootSpawn", "items": [{"amount": 1.0, "maxAmount": 1.0, "itemDef": "item:fishing.tackle"}]});
    let mut loot: Vec<Value> = serde_json::from_str(&files[6]).unwrap();
    loot.push(json!({"prefab": BOX_PATH, "type": chain[0], "initialLootSpawn": true, "maxDefinitionsToSpawn": 1, "loot": {"lootDefinition": table}}));
    files[6] = Value::Array(loot).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    let own = [(TACKLE_ITEM, "fishing.tackle", 1), (PRIZE, "test.prize", 100), (WOOD, "wood", 1000), (SCRAP, "scrap", 1000)];
    for (id, name, stack) in own.into_iter().chain(REWARDS.map(|(id, name, _)| (id, name, 100))) {
        items.push(json!({"itemid": id, "shortname": name, "stackable": stack, "category": "Misc", "flags": "0", "itemType": "Generic",
            "rarity": "None", "condition": {"enabled": false, "max": 0.0}, "components": []}));
    }
    files[3] = Value::Array(items).to_string();
    let mut parsed = crate::truth::parse(&files).unwrap();
    let mut missions: Value = serde_json::from_str(&truth("missions.json")?).unwrap();
    for m in missions["missions"].as_array_mut().unwrap() {
        m["positionGenerators"] = json!([]);
    }
    edit(missions["missions"].as_array_mut().unwrap());
    parsed.missions = crate::truth::missions::MissionData::from_json(&missions.to_string(), &parsed.prefabs).unwrap();
    parsed.missions.providers.insert(FISHERMAN, vec![TACKLE]);
    parsed.missions.providers.extend(LISTS.map(|(id, _, missions)| (id, missions.to_vec())));
    parsed.conversations = crate::truth::conversations::Conversations::from_json(&truth("conversations.json")?).unwrap();
    Some(Content { truth: parsed, physics: Some(crate::physics::Physics::empty()), ..Default::default() })
}

pub struct Talk {
    pub h: Harness,
    pub me: Entity,
    pub npc: Entity,
}

impl Talk {
    pub fn new(reward: Option<i32>) -> Option<Self> {
        Some(Self::on(content(reward)?, |_| {}))
    }

    pub fn on(content: Content, cfg: impl FnOnce(&mut ServerConfig)) -> Self {
        Self::beside(FISHERMAN, content, cfg)
    }

    pub fn beside(npc: u32, content: Content, cfg: impl FnOnce(&mut ServerConfig)) -> Self {
        let mut h = Harness::with_content(cfg, content);
        h.ticking = true;
        h.join(1, 7);
        let me = player(&h, 1);
        let pos = h.sim.world().get::<Transform>(me).unwrap().position;
        h.wake(1, pos);
        let npc = spawn(h.sim.world_mut(), npc, Vec3::new(pos.x, pos.y, pos.z + 1.0), None);
        h.advance_updates();
        Self { h, me, npc }
    }

    pub fn rpc_on(&mut self, e: Entity, id: u32, args: &[u8]) -> Vec<Packet> {
        let entity = self.h.sim.world().get::<crate::entity::Networkable>(e).unwrap().id.0;
        let mut out = self.h.send(1, RpcMessage { entity, name_id: id, args: args.to_vec() }.encode().unwrap());
        out.extend(self.h.advance_updates());
        packets(&out, 1)
    }

    pub fn rpc(&mut self, id: u32, args: &[u8]) -> Vec<Packet> {
        self.rpc_on(self.npc, id, args)
    }

    pub fn press(&mut self, node: i32, response: i32) -> Vec<Packet> {
        self.press_with(node, response, 0)
    }

    /// `mission`: the one picked in a mission list.
    pub fn press_with(&mut self, node: i32, response: i32, mission: u32) -> Vec<Packet> {
        let mut args = [node.to_le_bytes(), response.to_le_bytes(), [0; 4], mission.to_le_bytes()].concat();
        args.extend([0; 8]);
        self.rpc(SERVER_RESPONSE_PRESSED, &args)
    }

    pub fn accept(&mut self) {
        self.rpc(SERVER_BEGIN_TALKING, &[]);
        self.press(3, 0);
    }

    pub fn console(&mut self, line: &str) -> Vec<Packet> {
        let mut out = self.h.send(1, ConsoleCommandC2S(line.into()).encode().unwrap());
        out.extend(self.h.advance_updates());
        packets(&out, 1)
    }

    pub fn think(&mut self) {
        for _ in 0..5 {
            self.h.advance(Duration::from_millis(500));
        }
    }

    /// The mission's point where the player stands, then the tackle in its inventory.
    pub fn find_the_tackle(&mut self) {
        let (me, w) = (self.me, self.h.sim.world_mut());
        let at = w.get::<Transform>(me).unwrap().position;
        w.get_mut::<Player>(me).unwrap().missions.accepted[0].mission_points = vec![("movepos1".into(), at.into())];
        self.think();
        let w = self.h.sim.world_mut();
        let tackle = create(w, TACKLE_ITEM, 1).unwrap();
        give_item(w, me, tackle, GiveReason::PickedUp);
        self.think();
    }

    pub fn saved(&self) -> Missions {
        let w = self.h.sim.world();
        crate::persist::player_states::cached_missions(w, w.get::<Player>(self.me).unwrap().userid).cloned().unwrap()
    }

    pub fn done(&self) -> Vec<bool> {
        self.saved().missions[0].instance_data.as_ref().unwrap().objective_statuses.iter().map(|s| s.completed).collect()
    }

    pub fn amount(&self, item: i32) -> i32 {
        get_amount(self.h.sim.world(), self.me, item)
    }
}

pub fn rpc_args(ps: &[Packet], name: u32) -> Vec<Vec<u8>> {
    ps.iter().filter_map(|p| if let Packet::RpcMessage(r) = p { (r.name_id == name).then(|| r.args.clone()) } else { None }).collect()
}

pub fn lines(ps: &[Packet]) -> Vec<String> {
    ps.iter().filter_map(|p| if let Packet::ConsoleCommandS2C(c) = p { Some(c.0.clone()) } else { None }).collect()
}

/// The owner's snapshots' missions: (status, active index) of the last one sent.
pub fn sent(ps: &[Packet]) -> Option<(u32, i32)> {
    ps.iter().rev().find_map(|p| match p {
        Packet::Entities(e) => {
            let m = e.entity.base_player.as_ref()?.missions.as_ref()?;
            Some((m.missions.first().map_or(0, |m| m.mission_status), m.active_mission))
        }
        _ => None,
    })
}

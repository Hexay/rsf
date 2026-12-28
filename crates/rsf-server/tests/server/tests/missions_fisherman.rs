//! The fisherman's mission through the conversation RPCs, with build 26139947's own data.

use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Packet, Payload};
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
const TACKLE: u32 = 403_993_643;
const TACKLE_ITEM: i32 = 7_600_001;
const PRIZE: i32 = 7_600_002;
/// The dump's rewards and their amounts, under the test's own item ids.
const REWARDS: [(i32, &str, i32); 3] = [(7_600_003, "fishingrod.handmade", 1), (7_600_004, "grub", 15), (7_600_005, "harvestingtea", 1)];
const BOX: u32 = 0x7600_0022;
const BOX_PATH: &str = "assets/prefabs/missions/entities/tacklebox.prefab";
const COMPLETE: u32 = 0x7600_0101;
const FAILED: u32 = 0x7600_0102;
const START: u32 = 0x7600_0103;
const STATES: u32 = 0x7600_0104;

fn out(file: &str) -> Option<String> {
    std::fs::read_to_string(format!("{}/../../out/{file}", env!("CARGO_MANIFEST_DIR"))).ok()
}

fn truth(file: &str) -> Option<String> {
    out(&format!("truth/26139947/{file}"))
}

/// The mission's three rewards as dumped: the staged file until it is installed.
fn dumped_rewards() -> Option<Value> {
    let rewards = |json: String| {
        let v: Value = serde_json::from_str(&json).unwrap();
        let m = v["missions"].as_array().unwrap().iter().find(|m| m["$id"] == TACKLE).unwrap().clone();
        Some(m["defaultRewardChoices"].clone()).filter(|c| c[0]["rewards"][0]["Item"].is_object())
    };
    truth("missions.json").and_then(rewards).or_else(|| out("truth-stage/missions-2/missions.json").and_then(rewards))
}

/// `reward`: the test's own item for each of the mission's; `None` leaves them as an old dump's `<depth>`.
fn content(reward: Option<i32>, generators: Value) -> Option<Content> {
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
    let chain = ["WhitelistLootContainer", "LootContainer", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let fields = json!({"startHealth": 250.0, "inventorySlots": 6, "isLootable": true, "panelName": "genericsmall"});
    list.push(json!({"prefabID": BOX, "path": BOX_PATH, "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let bounds = json!({"center": {"x": 0.0, "y": 0.6, "z": 0.0}, "extents": {"x": 0.4, "y": 0.6, "z": 0.4}});
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": BOX, "components": [], "bounds": bounds}));
    files[2] = comps.to_string();
    let table = json!({"$name": "TackleSpawn", "$type": "LootSpawn", "items": [{"amount": 1.0, "maxAmount": 1.0, "itemDef": "item:fishing.tackle"}]});
    let mut loot: Vec<Value> = serde_json::from_str(&files[6]).unwrap();
    loot.push(json!({"prefab": BOX_PATH, "type": chain[0], "initialLootSpawn": true, "maxDefinitionsToSpawn": 1, "loot": {"lootDefinition": table}}));
    files[6] = Value::Array(loot).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    let own = [(TACKLE_ITEM, "fishing.tackle", 1), (PRIZE, "test.prize", 100)];
    for (id, name, stack) in own.into_iter().chain(REWARDS.map(|(id, name, _)| (id, name, 100))) {
        items.push(json!({"itemid": id, "shortname": name, "stackable": stack, "category": "Misc", "flags": "0", "itemType": "Generic",
            "rarity": "None", "condition": {"enabled": false, "max": 0.0}, "components": []}));
    }
    files[3] = Value::Array(items).to_string();
    let mut parsed = crate::truth::parse(&files).unwrap();
    let mut missions: Value = serde_json::from_str(&truth("missions.json")?).unwrap();
    // no terrain here: the beach generator can't sample, so the mission goes without its point
    for m in missions["missions"].as_array_mut().unwrap() {
        m["positionGenerators"] = json!([]);
        if m["$id"] == TACKLE {
            m["positionGenerators"] = generators.clone();
            for r in m["defaultRewardChoices"][0]["rewards"].as_array_mut().unwrap() {
                r["Item"] = reward.map_or(json!("<depth>"), |n| json!({"itemDef": "item:test.prize", "amount": n, "isBP": false}));
            }
        }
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
    fn new(reward: Option<i32>) -> Option<Self> {
        Self::with(reward, |_| {})
    }

    fn with(reward: Option<i32>, cfg: impl FnOnce(&mut ServerConfig)) -> Option<Self> {
        Self::on(content(reward, json!([]))?, cfg)
    }

    fn on(content: Content, cfg: impl FnOnce(&mut ServerConfig)) -> Option<Self> {
        let mut h = Harness::with_content(cfg, content);
        h.ticking = true;
        h.join(1, 7);
        let me = player(&h, 1);
        let pos = h.sim.world().get::<Transform>(me).unwrap().position;
        h.wake(1, pos);
        let npc = spawn(h.sim.world_mut(), FISHERMAN, Vec3::new(pos.x, pos.y, pos.z + 1.0), None);
        h.advance_updates();
        Some(Self { h, me, npc })
    }

    fn rpc(&mut self, id: u32, args: &[u8]) -> Vec<Packet> {
        let entity = self.h.sim.world().get::<crate::entity::Networkable>(self.npc).unwrap().id.0;
        let mut out = self.h.send(1, rsf_net::RpcMessage { entity, name_id: id, args: args.to_vec() }.encode().unwrap());
        out.extend(self.h.advance_updates());
        packets(&out, 1)
    }

    fn press(&mut self, node: i32, response: i32) -> Vec<Packet> {
        let mut args = [node.to_le_bytes(), response.to_le_bytes()].concat();
        args.extend([0; 16]);
        self.rpc(SERVER_RESPONSE_PRESSED, &args)
    }

    fn accept(&mut self) {
        self.rpc(SERVER_BEGIN_TALKING, &[]);
        self.press(3, 0);
    }

    fn think(&mut self) {
        for _ in 0..5 {
            self.h.advance(Duration::from_millis(500));
        }
    }

    /// The mission's point where the player stands, then the tackle in its inventory.
    fn find_the_tackle(&mut self) {
        let (me, w) = (self.me, self.h.sim.world_mut());
        let at = w.get::<Transform>(me).unwrap().position;
        w.get_mut::<Player>(me).unwrap().missions.accepted[0].mission_points = vec![("movepos1".into(), at.into())];
        self.think();
        let w = self.h.sim.world_mut();
        let tackle = create(w, TACKLE_ITEM, 1).unwrap();
        give_item(w, me, tackle, GiveReason::PickedUp);
        self.think();
    }

    fn saved(&self) -> Missions {
        let w = self.h.sim.world();
        crate::persist::player_states::cached_missions(w, w.get::<Player>(self.me).unwrap().userid).cloned().unwrap()
    }

    fn done(&self) -> Vec<bool> {
        self.saved().missions[0].instance_data.as_ref().unwrap().objective_statuses.iter().map(|s| s.completed).collect()
    }

    fn amount(&self, item: i32) -> i32 {
        get_amount(self.h.sim.world(), self.me, item)
    }
}

fn rpc_args(ps: &[Packet], name: u32) -> Vec<Vec<u8>> {
    ps.iter().filter_map(|p| if let Packet::RpcMessage(r) = p { (r.name_id == name).then(|| r.args.clone()) } else { None }).collect()
}

fn lines(ps: &[Packet]) -> Vec<String> {
    ps.iter().filter_map(|p| if let Packet::ConsoleCommandS2C(c) = p { Some(c.0.clone()) } else { None }).collect()
}

/// The owner's snapshots' missions: (status, active index) of the last one sent.
fn sent(ps: &[Packet]) -> Option<(u32, i32)> {
    ps.iter().rev().find_map(|p| match p {
        Packet::Entities(e) => {
            let m = e.entity.base_player.as_ref()?.missions.as_ref()?;
            Some((m.missions.first().map_or(0, |m| m.mission_status), m.active_mission))
        }
        _ => None,
    })
}

#[test]
fn the_fisherman_assigns_his_mission_once_through_the_conversation() {
    let Some(mut t) = Talk::new(None) else { return };
    assert_eq!((t.saved().active_mission, t.saved().missions.len()), (-1, 0));
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    let out = t.press(3, 0);
    assert_eq!(sent(&out), Some((1, 0)));
    let saved = t.saved();
    assert_eq!((saved.active_mission, saved.missions.len()), (0, 1));
    assert_eq!((saved.missions[0].mission_id, saved.missions[0].mission_status), (TACKLE, 1));
    assert_eq!(saved.missions[0].instance_data.as_ref().unwrap().objective_statuses.len(), 3);
    t.press(3, 0);
    assert_eq!(t.saved().missions.len(), 1);
}

#[test]
fn abandoning_fails_the_mission_and_starts_its_cooldown() {
    let Some(mut t) = Talk::new(None) else { return };
    t.accept();
    let mut out = t.h.send(1, rsf_net::ConsoleCommandC2S("player.abandonmission".into()).encode().unwrap());
    out.extend(t.h.advance_updates());
    let out = packets(&out, 1);
    assert_eq!(rpc_args(&out, FAILED), [[TACKLE.to_le_bytes(), 3i32.to_le_bytes()].concat()]);
    assert_eq!(sent(&out), Some((3, -1)));
    t.accept();
    assert_eq!(t.saved().missions[0].mission_status, 3);
    let me = t.me;
    let mut p = t.h.sim.world_mut().get_mut::<Player>(me).unwrap();
    p.missions.accepted[0].end_time_utc_seconds -= 301;
    t.accept();
    assert_eq!(t.saved().missions[0].mission_status, 1);
}

#[test]
fn returning_the_tackle_completes_the_mission_and_gives_the_rewards() {
    let Some(mut t) = Talk::new(Some(150)) else { return };
    t.accept();
    assert_eq!(t.done(), [false, false, false]);
    t.find_the_tackle();
    assert_eq!(t.done(), [true, true, false]);
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert_eq!((t.amount(TACKLE_ITEM), t.amount(PRIZE)), (0, 450));
    assert_eq!(rpc_args(&out, COMPLETE), [TACKLE.to_le_bytes()]);
    assert_eq!(sent(&out), Some((4, -1)));
    let lines = lines(&out);
    assert!(lines.iter().any(|l| l.contains("You have completed the mission : Tackle the day")), "{lines:?}");
    let notes: Vec<_> = lines.iter().filter(|l| l.starts_with(&format!(r#"note.inv "{PRIZE}""#))).collect();
    assert_eq!(notes.len(), 6, "each reward of 150 as 100 and 50: {notes:?}");
    // index, no speech node, "completed", no response states
    let start = rpc_args(&out, START);
    assert_eq!((start.len(), &start[0][4..]), (1, [&(-1i32).to_le_bytes()[..], &[1]].concat().as_slice()));
    assert!(rpc_args(&out, STATES).is_empty());
    t.accept();
    assert_eq!(t.saved().missions[0].mission_status, 4, "one hour of cooldown");
}

#[test]
fn the_tackle_box_holds_the_tackle_and_opens_for_its_player_only() {
    let Some(t) = Talk::new(None) else { return };
    let at = t.h.sim.world().get::<Transform>(t.me).unwrap().position;
    drop(t);
    let dir = std::env::temp_dir().join(format!("rsf-mission-points-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bits = [at.x, at.y, at.z - 1.0].map(|v| format!("{:08x}", v.to_bits()));
    let points = json!({"missionPoints": [{"flags": 1, "owner": "", "position": bits}]});
    std::fs::write(dir.join(format!("missionpoints.{}.{}.json", super::harness::SIZE, super::harness::SEED)), points.to_string()).unwrap();
    let generator = json!([{"identifier": "movepos1", "positionType": "MissionPoint", "Flags": "EasyMonument", "ExclusionFlags": "0",
        "relativeTo": "Provider", "minDistForMovePoint": 0.0, "maxDistForMovePoint": 150.0}]);
    let mut t = Talk::on(content(None, generator).unwrap(), |c| c.truth = dir.clone()).unwrap();
    t.accept();
    let w = t.h.sim.world_mut();
    let mut q = w.query::<(Entity, &crate::entity::Networkable)>();
    let (e, id) = q.iter(w).find(|(_, n)| n.prefab_id == BOX).map(|(e, n)| (e, n.id.0)).unwrap();
    let held: Vec<_> = w.get::<crate::loot::LootInventory>(e).unwrap().0.items.iter().map(|i| i.itemid).collect();
    assert_eq!(held, [TACKLE_ITEM]);
    let open = rsf_net::RpcMessage { entity: id, name_id: crate::loot::panel::RPC_OPEN_LOOT, args: Vec::new() }.encode().unwrap();
    let me = t.me;
    let looted = move |t: &Talk| t.h.sim.world().get::<crate::loot::panel::Looting>(me).and_then(|l| l.source);
    let accepted = std::mem::take(&mut t.h.sim.world_mut().get_mut::<Player>(me).unwrap().missions.accepted);
    let mut out = t.h.send(1, open.clone());
    out.extend(t.h.advance_updates());
    assert_eq!(looted(&t), None);
    assert!(lines(&packets(&out, 1)).iter().any(|l| l.contains("whitelistcontainer.noloot")));
    t.h.sim.world_mut().get_mut::<Player>(me).unwrap().missions.accepted = accepted;
    t.h.advance(Duration::from_secs(1));
    t.h.send(1, open);
    assert_eq!(looted(&t), Some(e));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_dumped_rewards_are_a_rod_grubs_and_a_tea() {
    let (Some(rewards), Some(mut content)) = (dumped_rewards(), content(None, json!([]))) else { return };
    let mut missions: Value = serde_json::from_str(&truth("missions.json").unwrap()).unwrap();
    for m in missions["missions"].as_array_mut().unwrap() {
        m["positionGenerators"] = json!([]);
        if m["$id"] == TACKLE {
            m["defaultRewardChoices"] = rewards.clone();
        }
    }
    let t = &mut content.truth;
    t.missions = crate::truth::missions::MissionData::from_json(&missions.to_string(), &t.prefabs).unwrap();
    t.missions.providers.insert(FISHERMAN, vec![TACKLE]);
    let mut t = Talk::on(content, |_| {}).unwrap();
    t.accept();
    t.find_the_tackle();
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert_eq!(rpc_args(&out, COMPLETE), [TACKLE.to_le_bytes()]);
    assert_eq!(REWARDS.map(|r| t.amount(r.0)), REWARDS.map(|r| r.2));
}

#[test]
fn an_undumped_reward_keeps_the_tackle_and_the_mission() {
    let Some(mut t) = Talk::new(None) else { return };
    t.accept();
    t.find_the_tackle();
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert!(lines(&out).iter().any(|l| l.contains("failed_check_rewards_space")), "{:?}", lines(&out));
    assert_eq!((t.amount(TACKLE_ITEM), t.saved().missions[0].mission_status), (1, 1));
}

#[test]
fn the_mission_is_still_there_after_a_restart_and_fails_on_a_disconnect() {
    let file: PathBuf = std::env::temp_dir().join(format!("rsf-player-states-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let cfg = |c: &mut ServerConfig| {
        c.epoch = Some(1_798_000_000.0);
        c.player_states = Some(Some(file.clone()));
    };
    let Some(mut t) = Talk::with(None, cfg) else { return };
    t.accept();
    t.think();
    let before = t.saved();
    crate::persist::player_states::save_player_states(t.h.sim.world_mut());
    drop(t);
    let mut t = Talk::with(None, cfg).unwrap();
    let after = t.saved();
    assert_eq!((after.active_mission, &after.missions), (0, &before.missions));
    t.h.disconnect(1);
    assert_eq!((t.saved().active_mission, t.saved().missions[0].mission_status), (-1, 3));
    drop(t);
    std::fs::remove_file(&file).unwrap();
}

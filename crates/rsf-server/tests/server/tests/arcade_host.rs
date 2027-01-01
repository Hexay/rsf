//! An arcade machine's host and bystanders (`deployable::games::arcade`), and what RPCs on a line
//! of lights or a tin can's wire answer (`deployable::electric::{string_lights, tin_can}`).

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_net::Packet;
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use crate::base::flags::{self, RESERVED5, RESERVED6};
use crate::entity::save::{SaveInfo, save};
use crate::math::Vec3;
use crate::sim::Content;

const ARCADE: u32 = 0x7600_0001;
const SEAT: u32 = 0x7600_0002;
const LIGHTS: u32 = 0x7600_0003;
const CAN: u32 = 0x7600_0004;
const COMBAT: [&str; 2] = ["BaseCombatEntity", "BaseEntity"];
/// What the server sends, and the id it has in this test's pool.
const REPLIES: [(&str, u32); 9] = [
    ("BeginHosting", 0x7600_0101),
    ("EndHosting", 0x7600_0102),
    ("GetEntityMessage", 0x7600_0103),
    ("GetSnapshotFromServer", 0x7600_0104),
    ("CLIENT_StartDeploying", 0x7600_0105),
    ("CLIENT_StopDeploying", 0x7600_0106),
    ("CLIENT_StartArming", 0x7600_0107),
    ("CLIENT_StopArming", 0x7600_0108),
    ("NoHost", 0x7600_0109),
];
const CALLS: [&str; 9] = [
    "StringLights.SERVER_RemovePoint",
    "BaseArcadeMachine.RequestAddScore",
    "BaseArcadeMachine.BroadcastEntityMessage",
    "BaseArcadeMachine.GetSnapshotFromClient",
    "StringLights.SERVER_StartDeploying",
    "StringLights.SERVER_StopDeploying",
    "ChristmasLights.SERVER_SetAnimationStyle",
    "TinCanAlarm.SERVER_StartArming",
    "TinCanAlarm.RPC_SetEndPoint",
];

/// The item the lights are laid from: any the fixture has that a fresh player doesn't carry.
fn bulbs() -> Value {
    let items: Vec<Value> = serde_json::from_str(&truth_files()[3]).unwrap();
    items.into_iter().find(|i| i["shortname"] != "rock" && i["shortname"] != "torch").unwrap()
}

fn arcade_parts() -> Value {
    let one = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let id = json!({"w": 1.0, "x": 0.0, "y": 0.0, "z": 0.0});
    json!({"prefabID": ARCADE, "path": "assets/test/arcade.prefab", "bounds": {"center": zero, "extents": one}, "$rootScale": one, "components": [{
        "$type": "ArcadeNetworkTrigger", "$name": "networkTrigger", "$path": "networkTrigger", "$enabled": true,
        "$interestLayers": 131_072, "$layer": 18, "$lossyScale": one, "$position": zero, "$rotation": id,
        "$colliders": [{"$type": "SphereCollider", "center": zero, "enabled": true, "isTrigger": true, "lossyScale": one, "radius": 8.0, "rotation": id}],
    }]})
}

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    for (name, id) in REPLIES {
        pool["byName"][name.to_lowercase()] = json!(id);
    }
    for key in CALLS {
        let id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
        pool["byName"][key.rsplit('.').next().unwrap().to_lowercase()] = json!(id);
    }
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, own: &[&str], fields: Value| {
        let chain = [own, &COMBAT].concat();
        list.push(json!({"prefabID": id, "path": format!("assets/test/{id:x}.prefab"), "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    };
    let seat = json!({"bone": "", "isDriver": true, "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "prefab": format!("assets/test/{SEAT:x}.prefab"), "rot": {"x": 0.0, "y": 180.0, "z": 0.0}});
    add(ARCADE, &["BaseArcadeMachine", "BaseVehicle", "BaseMountable"], json!({"startHealth": 100.0, "mountPoints": [seat]}));
    add(SEAT, &["BaseVehicleSeat", "BaseVehicleMountPoint", "BaseMountable"], json!({"startHealth": 100.0}));
    let bulbs = format!("item:{}", bulbs()["shortname"].as_str().unwrap());
    add(LIGHTS, &["ChristmasLights", "StringLights", "IOEntity", "DecayEntity"], json!({"startHealth": 100.0, "lengthPerAmount": 0.5, "itemToConsume": bulbs}));
    add(CAN, &["TinCanAlarm", "DecayEntity"], json!({"startHealth": 100.0, "maxWireLength": 6.0}));
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    comps["prefabs"].as_array_mut().unwrap().push(arcade_parts());
    files[2] = comps.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn spawn(w: &mut World, prefab: u32, at: Vec3) -> Entity {
    let e = crate::entity::spawn::create_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

/// Players 1 and 2 awake side by side, `prefab` 1 m from the first.
fn setup(prefab: u32) -> (Harness, Entity, Entity) {
    let mut h = Harness::with_content(|_| {}, content());
    h.join(1, 7);
    h.join(2, 8);
    let p = player(&h, 1);
    let at = h.sim.world().get::<crate::entity::Transform>(p).unwrap().position;
    h.wake(1, at);
    h.wake(2, Vec3::new(at.x + 1.0, at.y, at.z));
    let e = spawn(h.sim.world_mut(), prefab, Vec3::new(at.x, at.y, at.z + 1.0));
    h.advance(Duration::from_millis(200));
    (h, p, e)
}

fn call(h: &mut Harness, e: Entity, by: Entity, method: &str, args: &[u8]) {
    assert!(crate::deployable::scenario_rpc(h.sim.world_mut(), e, method, by, args), "{method}");
}

/// The replies of [`REPLIES`] each connection got since the last call, with their arguments.
fn replies(h: &mut Harness, conn: u64) -> Vec<(&'static str, Vec<u8>)> {
    let sent = h.advance(Duration::from_millis(50));
    of(&sent, conn)
}

fn of(sent: &[crate::net::NetCommand], conn: u64) -> Vec<(&'static str, Vec<u8>)> {
    packets(sent, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => REPLIES.iter().find(|n| n.1 == r.name_id).map(|n| (n.0, r.args.clone())),
            _ => None,
        })
        .collect()
}

fn saved(h: &Harness, e: Entity) -> rsf_proto::generated::protobuf::Entity {
    let info = SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: 0.0, frame: 0, for_disk: false, real: None };
    save(h.sim.world(), e, info).unwrap()
}

fn seated() ->(Harness, Entity, Entity, Entity) {
    let (mut h, p, e) = setup(ARCADE);
    let w = h.sim.world_mut();
    let at = w.get::<crate::entity::Transform>(e).unwrap().position;
    let seat = spawn(w, SEAT, at);
    crate::children::parenting::set_parent(w, seat, Some(e), 0, true, false);
    crate::vehicle::mount::mount_player(w, p, seat, at);
    crate::deployable::games::arcade::player_mounted(w, e, p);
    (h, p, e, seat)
}

#[test]
fn an_arcades_rider_hosts_until_it_leaves() {
    let (mut h, p, e, seat) = seated();
    assert_eq!(replies(&mut h, 1), [("BeginHosting", vec![])]);
    assert!(flags::has(h.sim.world(), e, RESERVED6) && flags::has(h.sim.world(), seat, RESERVED6));
    crate::vehicle::dismount::dismount_player(h.sim.world_mut(), p, seat, None);
    assert_eq!(replies(&mut h, 1), [("EndHosting", vec![])]);
    assert!(!flags::has(h.sim.world(), e, RESERVED6));
}

#[test]
fn a_hosts_messages_reach_everybody_near_the_machine() {
    let (mut h, p, e, _) = seated();
    replies(&mut h, 1);
    let text = [&3_u32.to_le_bytes()[..], &2_u32.to_le_bytes(), b"hi"].concat();
    call(&mut h, e, p, "BroadcastEntityMessage", &text);
    call(&mut h, e, p, "GetSnapshotFromClient", &[0]);
    let sent = h.advance(Duration::from_millis(50));
    let want = [("GetEntityMessage", text), ("GetSnapshotFromServer", vec![])];
    assert_eq!(of(&sent, 1), want);
    assert_eq!(of(&sent, 2), want);
}

#[test]
fn an_arcades_scores_are_saved_best_first() {
    let (mut h, p, e, _) = seated();
    for score in [2, 9, 4, 1, 7, 3, 1] {
        call(&mut h, e, p, "RequestAddScore", &i32::to_le_bytes(score));
    }
    let scores = saved(&h, e).arcade_machine.unwrap().scores;
    assert_eq!(scores.iter().map(|s| s.score).collect::<Vec<_>>(), [9, 7, 4, 3, 2]);
    assert!(scores.iter().all(|s| s.player_id != 0 && s.display_name.is_some()));
}

#[test]
fn a_light_line_is_one_players_at_a_time() {
    let (mut h, p, e) = setup(LIGHTS);
    let other = player(&h, 2);
    call(&mut h, e, p, "SERVER_StartDeploying", &[]);
    call(&mut h, e, other, "SERVER_StartDeploying", &[]);
    call(&mut h, e, other, "SERVER_StopDeploying", &[]);
    assert!(flags::has(h.sim.world(), e, RESERVED5));
    call(&mut h, e, p, "SERVER_StopDeploying", &[]);
    assert!(!flags::has(h.sim.world(), e, RESERVED5));
    assert_eq!(replies(&mut h, 1), [("CLIENT_StartDeploying", vec![]), ("CLIENT_StopDeploying", vec![])]);
    assert_eq!(replies(&mut h, 2), []);
}

/// accept-silent-v1: the lights' update when the bot that laid them left.
#[test]
fn a_light_line_is_free_once_its_player_left() {
    let (mut h, p, e) = setup(LIGHTS);
    call(&mut h, e, p, "SERVER_StartDeploying", &[]);
    h.advance(Duration::from_millis(500));
    assert!(flags::has(h.sim.world(), e, RESERVED5));
    h.disconnect(1);
    h.advance(Duration::from_millis(100));
    assert!(!flags::has(h.sim.world(), e, RESERVED5));
    let other = player(&h, 2);
    call(&mut h, e, other, "SERVER_StartDeploying", &[]);
    assert_eq!(replies(&mut h, 2), [("CLIENT_StartDeploying", vec![])]);
}

#[test]
fn a_light_line_saves_its_animation() {
    let (mut h, p, e) = setup(LIGHTS);
    let style = |h: &Harness| saved(h, e).light_string.unwrap().animation_style;
    assert_eq!(style(&h), 1);
    call(&mut h, e, p, "SERVER_SetAnimationStyle", &i32::to_le_bytes(99));
    assert_eq!(style(&h), 7);
}

#[test]
fn a_removed_point_gives_its_length_back_as_a_pickup() {
    use rsf_proto::generated::protobuf::{LightString, LightStringStringPoint};
    let (mut h, p, e) = setup(LIGHTS);
    call(&mut h, e, p, "SERVER_StartDeploying", &[]);
    let point = |x: f32| LightStringStringPoint { point: super::building_harness::v3(x, 0.0, 0.0), ..Default::default() };
    let line = LightString { points: vec![point(0.0), point(1.0)], length_used: 3, ..Default::default() };
    h.sim.world_mut().get_mut::<crate::entity::saved::Restored>(e).unwrap().0.light_string = Some(Box::new(line));
    h.advance(Duration::from_millis(50));
    call(&mut h, e, p, "SERVER_RemovePoint", &[]);
    let id = bulbs()["itemid"].as_i64().unwrap();
    let sent = super::building_harness::commands(&packets(&h.advance(Duration::from_millis(50)), 1));
    assert_eq!(sent.iter().filter(|c| c.starts_with("note.inv")).collect::<Vec<_>>(), [&format!("note.inv \"{id}\" \"2\" \"\" \"2\"")]);
    let left = saved(&h, e).light_string.unwrap();
    assert_eq!((left.points.len(), left.length_used), (0, 1));
}

#[test]
fn a_cans_wire_ends_where_its_setter_can_reach() {
    let (mut h, p, e) = setup(CAN);
    let at = h.sim.world().get::<crate::entity::Transform>(e).unwrap().position;
    let arg = |y: f32| [at.x, y, at.z].map(f32::to_le_bytes).concat();
    let end = |h: &Harness| saved(h, e).tin_can_alarm.unwrap().end_point.y;
    call(&mut h, e, p, "RPC_SetEndPoint", &arg(at.y + 20.0));
    assert_eq!(end(&h), 0.0);
    call(&mut h, e, p, "SERVER_StartArming", &[]);
    call(&mut h, e, p, "RPC_SetEndPoint", &arg(at.y + 1.5));
    assert_eq!(end(&h), at.y + 1.5);
    assert!(!flags::has(h.sim.world(), e, RESERVED5));
    assert_eq!(replies(&mut h, 1), [("CLIENT_StartArming", vec![]), ("CLIENT_StopArming", vec![])]);
}

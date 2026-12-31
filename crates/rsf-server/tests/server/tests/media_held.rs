//! Boom boxes and the cassette recorder through the client's RPCs, with 26139947's prefab values
//! (accept-everyday-v9a on vanilla): station addresses, playback, wear, the volume's sync var.

use std::time::Duration;

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player, truth_files};
use super::metabolism_fixture::{give, hold_a, rpc, rpc_ids};
use crate::base::flags::{ON, RESERVED8};
use crate::conn::convars::ConsoleVars;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::inventory::PlayerInventory;
use crate::entity::save::SaveInfo;
use crate::entity::sync_vars::SentLog;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

const BOX_ITEM: i32 = 761_101;
const RECORDER_ITEM: i32 = 761_102;
const DEPLOYED: u32 = 0x7611_0003;
const DEPLOYED_RECORDER: u32 = 0x7611_0004;
const STATIC: u32 = 0x7611_0005;
const URL: &str = "http://127.0.0.1/a";
const RADIO_CHANGED: u32 = 0x7611_1003;

/// The id the client sends for `Class.Method`.
fn rpc_id(key: &str) -> u32 {
    *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0
}

fn content() -> Content {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    for (item, prefab, class) in [(BOX_ITEM, 0x7611_0001, "HeldBoomBox"), (RECORDER_ITEM, 0x7611_0002, "RecorderTool")] {
        let path = format!("assets/test/{class}.weapon.prefab").to_lowercase();
        prefabs.push(json!({"prefabID": prefab, "path": path, "type": class, "typeChain": [class, "HeldEntity", "BaseEntity"],
            "fields": {"handBone": "r_prop"}}));
        items.push(json!({"itemid": item, "shortname": class.to_lowercase(), "stackable": 1, "flags": "0", "itemType": "Generic",
            "category": "Fun", "condition": {"enabled": true, "max": 100.0},
            "components": [{"$type": "ItemModEntity", "entityPrefab": path, "playerOnlyEntity": false}]}));
    }
    prefabs.push(json!({"prefabID": DEPLOYED, "path": "assets/test/boombox.deployed.prefab", "type": "DeployableBoomBox",
        "typeChain": ["DeployableBoomBox", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 1}}));
    prefabs.push(json!({"prefabID": DEPLOYED_RECORDER, "path": "assets/test/cassetterecorder.deployed.prefab", "type": "DeployedRecorder",
        "typeChain": ["DeployedRecorder", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 1}}));
    prefabs.push(json!({"prefabID": STATIC, "path": "assets/test/boombox.static.prefab", "type": "DeployableBoomBox",
        "typeChain": ["DeployableBoomBox", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 1}}));
    let half = json!({"x": 0.5, "y": 0.5, "z": 0.5});
    let mut parts: Value = serde_json::from_str(&files[2]).unwrap();
    for (prefab, path) in [(DEPLOYED_RECORDER, "assets/test/cassetterecorder.deployed.prefab"), (STATIC, "assets/test/boombox.static.prefab")] {
        parts["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": prefab, "path": path,
            "bounds": {"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": half}, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": []}));
    }
    files[2] = parts.to_string();
    files[1] = Value::Array(prefabs).to_string();
    files[3] = Value::Array(items).to_string();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["onradioipchanged"] = json!(RADIO_CHANGED);
    files[0] = pool.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn fight(stations: &str) -> Fight {
    let mut f = Fight::with(content());
    let vars = json!([{"fullName": "boombox.serverurllist", "current": stations, "type": "String", "flags": ["ServerAdmin"], "variable": true}]);
    f.h.sim.world_mut().insert_resource(ConsoleVars::from_json(&vars.to_string()).unwrap());
    f
}

/// A holds one of `item`: its item uid, held entity and that one's net id.
fn holding(f: &mut Fight, item: i32) -> (u64, Entity, u64) {
    let (uid, held) = give(&mut f.h, 1, item, 1);
    hold_a(f, uid);
    f.a_item = uid;
    f.wait(1.0);
    let e = *f.h.sim.world().resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(held)).unwrap();
    (uid, e, held)
}

fn send(f: &mut Fight, target: u64, name: &str, args: Vec<u8>) -> Vec<NetCommand> {
    f.wait(0.1);
    let out = f.h.send(1, rpc(target, rpc_id(name), args));
    f.h.advance(Duration::from_millis(600));
    out
}

fn url(s: &str) -> Vec<u8> {
    [&(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat()
}

fn saved(f: &Fight, e: Entity) -> ProtoEntity {
    let info = SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: 0.0, frame: 0, for_disk: false, real: None };
    crate::entity::save::save(f.h.sim.world(), e, info).unwrap()
}

fn radio(f: &Fight, e: Entity) -> (String, u64) {
    let b = saved(f, e).boom_box.expect("BoomBox.Save always writes");
    (b.radio_ip.unwrap(), b.assigned_radio_by)
}

#[test]
fn a_listed_station_is_taken_and_stops_the_playback() {
    let mut f = fight(&format!("rsf,{URL}"));
    let (_, e, held) = holding(&mut f, BOX_ITEM);
    assert_eq!(radio(&f, e), ("rustradio.facepunch.com".into(), 0));
    send(&mut f, held, "HeldBoomBox.ServerTogglePlay", vec![1]);
    assert!(ctx::has(f.h.sim.world(), e, ON));
    let out = send(&mut f, held, "HeldBoomBox.Server_UpdateRadioIP", url(URL));
    let me = player(&f.h, 1);
    assert_eq!(radio(&f, e), (URL.into(), crate::deployable::ctx::userid(f.h.sim.world(), me)));
    assert!(rpc_ids(&out, 1).contains(&RADIO_CHANGED));
    assert!(!ctx::has(f.h.sim.world(), e, ON));
}

#[test]
fn a_held_box_keeps_its_station_through_a_load() {
    let mut f = fight(&format!("rsf,{URL}"));
    let (_, e, held) = holding(&mut f, BOX_ITEM);
    send(&mut f, held, "HeldBoomBox.Server_UpdateRadioIP", url(URL));
    let set = radio(&f, e);
    let record = saved(&f, e);
    let w = f.h.sim.world_mut();
    w.entity_mut(e).remove::<crate::deployable::media::stations::BoomBox>();
    crate::persist::rehydrate::held(w, e, &record);
    assert_eq!((radio(&f, e), set.0.as_str()), (set.clone(), URL));
}

#[test]
fn only_the_lists_addresses_are_stations() {
    // an odd count is no list at all; of two entries with one name the first counts
    for (list, to) in [("", URL), ("rsf,http://127.0.0.1/a,b", URL), ("a,http://127.0.0.1/b,a,http://127.0.0.1/a", URL), ("rsf,http://127.0.0.1/a", "rsf")] {
        let mut f = fight(list);
        let (_, e, held) = holding(&mut f, BOX_ITEM);
        let out = send(&mut f, held, "HeldBoomBox.Server_UpdateRadioIP", url(to));
        assert_eq!(radio(&f, e).1, 0, "{list}");
        assert!(!rpc_ids(&out, 1).contains(&RADIO_CHANGED), "{list}");
    }
}

#[test]
fn a_held_box_wears_a_fortieth_a_second() {
    let mut f = fight("");
    let (uid, _, held) = holding(&mut f, BOX_ITEM);
    f.wait(0.1);
    f.h.send(1, rpc(held, rpc_id("HeldBoomBox.ServerTogglePlay"), vec![1]));
    // one frame per tick: a repeating invoke runs once a frame
    for _ in 0..5 {
        f.h.advance(Duration::from_millis(500));
    }
    let me = player(&f.h, 1);
    let condition = f.h.sim.world().get::<PlayerInventory>(me).unwrap().containers.item(uid).unwrap().condition;
    assert_eq!(condition.map(|c| c.0), Some(100.0f32 - 0.025 - 0.025));
}

#[test]
fn the_recorder_plays_and_stops() {
    let mut f = fight("");
    let (_, e, held) = holding(&mut f, RECORDER_ITEM);
    for (byte, on) in [(1, true), (0, false)] {
        send(&mut f, held, "RecorderTool.Server_TogglePlaying", vec![byte]);
        assert_eq!(ctx::has(f.h.sim.world(), e, ON), on);
        assert_eq!(saved(&f, e).base_entity.unwrap().flags & ON != 0, on);
    }
}

#[test]
fn a_thrown_recorder_plays_and_stops() {
    let mut f = fight("");
    let at = Vec3::new(f.a_pos.x, f.a_pos.y + 1.0, f.a_pos.z + 1.5);
    let e = spawn(f.h.sim.world_mut(), DEPLOYED_RECORDER, at, None);
    let recorder = id(f.h.sim.world(), e);
    for (byte, on) in [(1, true), (0, false)] {
        send(&mut f, recorder, "DeployedRecorder.ServerTogglePlay", vec![byte]);
        assert_eq!(ctx::has(f.h.sim.world(), e, ON), on);
    }
}

/// accept-cassettes-v1: a corner meets the ground before the middle reaches the boom box beside it.
#[test]
fn a_thrown_recorders_edge_lands_beside_a_box() {
    use rsf_physics::library::{ColliderLibrary, Part, PartShape};
    use rsf_physics::{Collider, Geom, Obb, Quat, v3};
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: v3(0.0, 0.0, 0.0), size: v3(0.4, 0.1, 0.4) };
    library.insert_prefab(DEPLOYED_RECORDER, vec![Part { layer: 0, exclude_layers: 0, chain: vec![], shape }]);
    let physics = crate::physics::Physics { library: std::sync::Arc::new(library), ..crate::physics::Physics::empty() };
    let mut f = Fight::with(Content { physics: Some(physics), ..content() });
    let at = Vec3::new(f.a_pos.x + 3.0, f.a_pos.y + 3.0, f.a_pos.z);
    let w = f.h.sim.world_mut();
    w.resource_mut::<crate::combat::data::CombatData>().layers = Some([u32::MAX; 32]);
    let boombox = spawn(w, STATIC, Vec3::new(at.x, at.y - 0.6, at.z), None);
    let boombox = id(w, boombox);
    let solid = |x: f32, y: f32, half, owner| {
        let geom = Geom::Box(Obb { center: v3(at.x + x, at.y + y, at.z), rotation: Quat::IDENTITY, half });
        Collider { geom, layer: 0, owner, px: None }
    };
    let physics = w.resource::<crate::physics::Physics>();
    physics.world.add_dynamic(solid(0.17, -0.35, v3(0.05, 0.05, 0.3), 0));
    physics.world.add_dynamic(solid(0.0, -0.6, v3(0.1, 0.1, 0.1), boombox));
    let e = spawn(w, DEPLOYED_RECORDER, at, None);
    let body = crate::weapons::flight::Body::new(w, e, v3(0.0, 0.0, 0.0));
    w.entity_mut(e).insert(body);
    f.h.advance(Duration::from_secs(1));
    let w = f.h.sim.world();
    assert!(w.get::<crate::weapons::world_object::Parented>(e).is_none(), "on the ground, not on the box");
    // the height is box_sweep's TODO(exact)
    let x = w.get::<crate::entity::Transform>(e).unwrap().position.x - at.x;
    assert!((0.12 - 1e-3..=0.2 + 1e-3).contains(&x), "where the box's edge overlaps the ground: {x}");
}

#[test]
fn a_playing_static_box_takes_a_fortieth_a_second() {
    let mut f = fight("");
    let at = Vec3::new(f.a_pos.x, f.a_pos.y + 1.0, f.a_pos.z + 1.5);
    let e = spawn(f.h.sim.world_mut(), STATIC, at, None);
    let boom_box = id(f.h.sim.world(), e);
    let health = |f: &Fight| f.h.sim.world().get::<crate::combat::hurt::Combat>(e).unwrap().health;
    f.wait(0.1);
    f.h.send(1, rpc(boom_box, rpc_id("DeployableBoomBox.ServerTogglePlay"), vec![1]));
    for _ in 0..5 {
        f.h.advance(Duration::from_millis(500));
    }
    assert_eq!(health(&f), 100.0f32 - 0.025 - 0.025);
    f.h.send(1, rpc(boom_box, rpc_id("DeployableBoomBox.ServerTogglePlay"), vec![0]));
    for _ in 0..4 {
        f.h.advance(Duration::from_millis(500));
    }
    assert_eq!(health(&f), 100.0f32 - 0.025 - 0.025, "a stopped box");
}

#[test]
fn a_volume_step_goes_out_as_the_sync_var() {
    let mut f = fight("");
    let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + 1.5);
    let w = f.h.sim.world_mut();
    w.insert_resource(SentLog::default());
    let e = spawn(w, DEPLOYED, at, None);
    let box_id = id(w, e);
    ctx::set(w, e, RESERVED8 | ON, true);
    let me = player(&f.h, 1);
    let key = "DeployableBoomBox.Server_UpdateVolume";
    let step = crate::deployable::media::handler(key).unwrap();
    for (up, volume) in [(0, 0.8f32), (1, 1.0)] {
        step(f.h.sim.world_mut(), &Rpc { player: me, target: e, key, args: &[up] }).unwrap();
        f.h.advance(Duration::from_millis(600));
        let sent = f.h.sim.world().resource::<SentLog>().0.last().cloned();
        assert_eq!(sent, Some((box_id, 1, volume.to_le_bytes().to_vec())));
        assert_eq!(saved(&f, e).base_entity.unwrap().sync_vars, Some(volume.to_le_bytes().to_vec()));
    }
}

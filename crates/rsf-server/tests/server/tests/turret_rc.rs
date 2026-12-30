//! An auto turret's remote-control identifier through its RPCs (`deployable::electric::turret_rc`).

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::Harness;
use crate::entity::save::{SaveInfo, save};
use crate::math::Vec3;
use crate::sim::Content;

const TURRET: u32 = 0x7600_0011;
const CALLS: [&str; 3] = ["AutoTurret.AddSelfAuthorize", "AutoTurret.Server_SetID", "AutoTurret.Server_AdminUpdateIdentifier"];

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    for key in CALLS {
        let id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
        pool["byName"][key.rsplit('.').next().unwrap().to_lowercase()] = json!(id);
    }
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["AutoTurret", "ContainerIOEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let fields = json!({"startHealth": 1000.0, "numSlots": 7});
    list.push(json!({"prefabID": TURRET, "path": "assets/test/turret.prefab", "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn spawn(h: &mut Harness, at: Vec3) -> Entity {
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::create_prefab(w, TURRET, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

pub(super) fn setup() -> (Harness, Entity, Entity, Entity) {
    let mut h = Harness::with_content(|_| {}, content());
    h.join(1, 7);
    let p = player(&h, 1);
    let at = h.sim.world().get::<crate::entity::Transform>(p).unwrap().position;
    h.wake(1, at);
    let a = spawn(&mut h, Vec3::new(at.x, at.y, at.z + 1.0));
    let b = spawn(&mut h, Vec3::new(at.x, at.y, at.z - 1.0));
    h.advance(Duration::from_millis(200));
    (h, p, a, b)
}

fn call(h: &mut Harness, e: Entity, by: Entity, method: &str, texts: &[&str]) {
    let args: Vec<u8> = texts.iter().flat_map(|t| [&(t.len() as u32).to_le_bytes()[..], t.as_bytes()].concat()).collect();
    assert!(crate::deployable::scenario_rpc(h.sim.world_mut(), e, method, by, &args), "{method}");
}

fn saved_id(h: &Harness, e: Entity, for_disk: bool) -> Option<String> {
    let info = SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: 0.0, frame: 0, for_disk, real: None };
    save(h.sim.world(), e, info).unwrap().rc_entity.map(|r| r.identifier.unwrap_or_default())
}

#[test]
fn an_authorized_player_names_a_turret_and_only_the_disk_save_tells() {
    let (mut h, p, a, b) = setup();
    call(&mut h, a, p, "Server_SetID", &["", "GATE1"]);
    assert_eq!(saved_id(&h, a, true).as_deref(), Some(""), "not on the list");
    call(&mut h, a, p, "AddSelfAuthorize", &[]);
    call(&mut h, a, p, "Server_SetID", &["", "GATE1"]);
    assert_eq!(saved_id(&h, a, true).as_deref(), Some("GATE1"));
    assert_eq!(saved_id(&h, a, false), None);
    call(&mut h, a, p, "Server_SetID", &["", "GATE2"]);
    assert_eq!(saved_id(&h, a, true).as_deref(), Some("GATE1"), "the old id must match");
    call(&mut h, b, p, "AddSelfAuthorize", &[]);
    call(&mut h, b, p, "Server_SetID", &["", "GATE1"]);
    assert_eq!(saved_id(&h, b, true).as_deref(), Some(""), "the id is taken");
}

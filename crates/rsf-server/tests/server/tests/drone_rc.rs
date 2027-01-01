//! A drone's `SERVER_RequestOpenRCPanel` as a client sends it (`deployable::electric::drone_rc`).

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, TickStream};
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets, tick};
use super::metabolism_fixture::rpc;
use crate::base::flags::{self, RESERVED2};
use crate::deployable::signs::access::OwnerId;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::sim::Content;

const DRONE: u32 = 0x7600_0021;
const OPEN_PANEL: u32 = 0x7600_0022;
const KEY: &str = "RemoteControlEntity.SERVER_RequestOpenRCPanel";

fn method() -> u32 {
    *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == KEY)).unwrap().0
}

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["server_requestopenrcpanel"] = json!(method());
    pool["byName"]["client_openrcpanel"] = json!(OPEN_PANEL);
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["Drone", "RemoteControlEntity", "BaseCombatEntity", "BaseEntity"];
    let fields = json!({"startHealth": 100.0, "rcIdentifier": ""});
    list.push(json!({"prefabID": DRONE, "path": "assets/test/drone.prefab", "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let bounds = json!({"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": 0.58, "y": 0.2, "z": 0.58}});
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": DRONE, "path": "assets/test/drone.prefab", "bounds": bounds,
        "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": []}));
    files[2] = comps.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

struct Scene {
    h: Harness,
    ticks: TickStream,
    at: Vec3,
    drone: Entity,
}

impl Scene {
    fn new() -> Self {
        let mut h = Harness::with_content(|_| {}, content());
        h.join(1, 7);
        let at = h.sim.world().get::<Transform>(player(&h, 1)).unwrap().position;
        let (ticks, _) = h.wake(1, at);
        let w = h.sim.world_mut();
        let drone = crate::entity::spawn::create_prefab(w, DRONE, Vec3::new(at.x, at.y, at.z + 1.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, drone);
        Self { h, ticks, at, drone }
    }

    /// The arguments of each panel the caller is told to open.
    fn panels(&mut self) -> Vec<Vec<u8>> {
        self.h.advance(Duration::from_secs(2));
        // a client silent for 0.8 s is stalled: its RPCs are dropped
        let t = tick(&mut self.ticks, self.at, Vec3::ZERO);
        self.h.send(1, t);
        let id = self.h.sim.world().get::<Networkable>(self.drone).unwrap().id.0;
        let out = self.h.send(1, rpc(id, method(), Vec::new()));
        let open = |p: Packet| match p {
            Packet::RpcMessage(m) if m.name_id == OPEN_PANEL => Some(m.args),
            _ => None,
        };
        packets(&out, 1).into_iter().filter_map(open).collect()
    }
}

#[test]
fn only_its_owner_opens_a_resting_drones_panel() {
    let mut s = Scene::new();
    assert!(s.panels().is_empty(), "nobody's drone");
    let owner = crate::deployable::ctx::userid(s.h.sim.world(), player(&s.h, 1));
    s.h.sim.world_mut().entity_mut(s.drone).insert(OwnerId(owner));
    assert_eq!(s.panels(), [vec![0; 4]], "one panel with an empty id");
    flags::set(s.h.sim.world_mut(), s.drone, RESERVED2, true);
    assert!(s.panels().is_empty(), "while it is flown");
}

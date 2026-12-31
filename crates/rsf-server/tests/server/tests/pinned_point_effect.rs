//! A recorded in-window spawn on a monument's spawn point (`spawn_group::pinned::object_spawned`):
//! a member of the group, seen with the point's `spawnEffect`.

use rsf_net::Packet;
use serde_json::json;

use super::harness::{client, packets};
use super::invoke_effects::{CRATE, live, spawn};
use crate::entity::Networkable;
use crate::math::Vec3;
use crate::spawn_group::{Live, SpawnGroups, anchored, pinned};
use crate::truth::StringPool;

const AT: Vec3 = Vec3::new(5.0, 1.0, 5.0);
const PLACED: (&str, u32) = ("assets/test/placed.prefab", 0x7500_00f1);

/// How many placed effects a player nearby gets, and the group's members, for a spawn at `pos`.
fn effects_and_members(pos: Vec3) -> (usize, usize) {
    let mut h = live();
    h.join(1, client(1));
    h.wake(1, AT);
    let w = h.sim.world_mut();
    w.resource_mut::<StringPool>().insert(PLACED.0, PLACED.1);
    let v = json!({"numToSpawnPerTickMin": 1, "numToSpawnPerTickMax": 1, "maxPopulation": 1, "isSpawnerActive": true, "$active": true, "$registered": true,
        "respawnDelayMin": "Infinity", "respawnDelayMax": "Infinity", "$rotation": {"w": 1.0},
        "$points": [{"$type": "GenericSpawnPoint", "$position": {"x": AT.x, "y": AT.y, "z": AT.z}, "$rotation": {"w": 1.0}, "spawnEffect": PLACED.0}]});
    let mut def = anchored::parse(&v, w.resource::<StringPool>());
    (def.registered, def.points[0].position) = (true, AT);
    def.prefabs = vec![(Some(CRATE), 1)];
    let one = Live { free: vec![true], def, spawned: Vec::new(), clock: None, anchor: None, attach: None, owner: None, objects_removed: 0 };
    w.insert_resource(SpawnGroups { live: vec![one], ..Default::default() });
    let e = spawn(w, CRATE, pos);
    let uid = w.get::<Networkable>(e).unwrap().id.0;
    pinned::object_spawned(w, uid, CRATE, pos);
    pinned::object_spawned(w, uid, CRATE, pos);
    let members = w.resource::<SpawnGroups>().live[0].spawned.len();
    let out = h.step(Vec::new());
    let seen = packets(&out, 1).iter().filter(|p| matches!(p, Packet::Effect(e) if e.0.pooledstringid == PLACED.1)).count();
    (seen, members)
}

#[test]
fn a_recorded_spawn_on_a_point_runs_its_effect_once() {
    assert_eq!(effects_and_members(AT), (1, 1));
}

#[test]
fn a_recorded_spawn_off_the_point_runs_none() {
    assert_eq!(effects_and_members(Vec3::new(7.0, 1.0, 5.0)), (0, 0));
}

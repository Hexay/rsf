//! `OnParentRemoved` of the classes that don't just die with their parent: a cassette recorder drops,
//! a pager stays at its local pose, a water purifier breaks (`DestroyMode.Gib`).

use std::time::Duration;

use rsf_net::{DestroyMode, Packet};
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, truth_files};
use super::harness::packets;
use crate::entity::{NetId, NetIndex, Transform, kill::kill};
use crate::math::Vec3;
use crate::sim::Content;

const HOST: u32 = 0x7612_0001;
const CHILD: u32 = 0x7612_0002;

/// A child of `class` 1 m above its host, the host killed: the child's position after (`None`: gone), the host's, and
/// the mode of the child's first destroy.
fn host_killed(class: &str) -> (Option<Vec3>, Vec3, Option<DestroyMode>) {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    for (prefab, class) in [(HOST, "StorageContainer"), (CHILD, class)] {
        prefabs.push(json!({"prefabID": prefab, "path": format!("assets/test/parent.{prefab}.prefab"), "type": class,
            "typeChain": [class, "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    }
    files[1] = Value::Array(prefabs).to_string();
    let mut f = Fight::with(Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() });
    let at = Vec3::new(f.a_pos.x + 1.0, f.a_pos.y, f.a_pos.z + 1.0);
    let w = f.h.sim.world_mut();
    let host = spawn(w, HOST, at, None);
    let child = spawn(w, CHILD, Vec3::new(at.x, at.y + 1.0, at.z), Some(host));
    let child = id(w, child);
    f.h.advance(Duration::from_millis(200));
    let w = f.h.sim.world_mut();
    kill(w, host);
    let left = w.resource::<NetIndex>().0.get(&NetId(child)).copied();
    let left = left.map(|e| {
        assert_eq!(crate::children::parent_of(w, e), None);
        w.get::<Transform>(e).unwrap().position
    });
    let out = f.h.advance(Duration::from_millis(5));
    let mode = packets(&out, 1).iter().find_map(|p| match p {
        Packet::EntityDestroy(d) if d.id == child => Some(d.mode),
        _ => None,
    });
    (left, at, mode)
}

#[test]
fn a_stuck_recorder_stays_where_it_is() {
    let (left, host, _) = host_killed("DeployedRecorder");
    let left = left.expect("unstuck, not killed");
    assert!((left.y - host.y - 1.0).abs() < 1e-3 && (left.x - host.x).abs() < 1e-3, "{left:?} on {host:?}");
}

#[test]
fn a_pager_keeps_its_local_pose() {
    let left = host_killed("PagerEntity").0.expect("unparented, not killed");
    assert!(left.x.abs() < 1e-3 && (left.y - 1.0).abs() < 1e-3 && left.z.abs() < 1e-3, "{left:?}");
}

#[test]
fn a_water_purifier_breaks() {
    let (left, _, mode) = host_killed("WaterPurifier");
    assert_eq!((left.is_some(), mode), (false, Some(DestroyMode::GIB)));
}

#[test]
fn any_other_child_dies_plainly() {
    let (left, _, mode) = host_killed("StorageContainer");
    assert_eq!((left.is_some(), mode), (false, Some(DestroyMode::NONE)));
}

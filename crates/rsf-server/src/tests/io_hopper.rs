//! Hopper (`io::industrial::hopper`): the mount flags its parent box sets on `SetParent`.

use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use crate::math::Vec3;
use crate::sim::Content;

const HOPPER: u32 = 3_000_000_001;
const FLAT_BOX: u32 = 3_000_000_002;
const BARREL_BOX: u32 = 3_000_000_003;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": HOPPER, "path": "assets/prefabs/deployable/hopper/hopper.deployed.prefab", "type": "Hopper",
        "typeChain": ["Hopper", "IndustrialEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"ioType": "Electric", "inputs": [{"niceName": "Power In", "type": "Electric"}, {"niceName": "Industrial In", "type": "Industrial"}],
            "outputs": [{"niceName": "Industrial Out", "type": "Industrial"}]}}));
    for (id, path, mount) in [(FLAT_BOX, "box.flat.prefab", "Flat"), (BARREL_BOX, "box.barrel.prefab", "Barrel")] {
        e.push(json!({"prefabID": id, "path": format!("assets/test/{path}"), "type": "BoxStorage",
            "typeChain": ["BoxStorage", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
            "fields": {"inventorySlots": 12, "HopperMountType": mount}}));
    }
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    for id in [HOPPER, FLAT_BOX, BARREL_BOX] {
        c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": id, "components": [],
            "bounds": {"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.5, "y": 0.5, "z": 0.5}}}));
    }
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// The hopper's flags after it is parented to a fresh `parent` box.
fn mounted_flags(parent: u32) -> i32 {
    let mut f = Fight::with(content());
    let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + 2.0);
    let w = f.h.sim.world_mut();
    let one = Vec3::new(1.0, 1.0, 1.0);
    let bx = crate::entity::spawn::spawn_prefab(w, parent, at, Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, bx);
    let hopper = crate::entity::spawn::spawn_prefab(w, HOPPER, at, Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, hopper);
    assert!(crate::io::node_id(w, hopper).is_some(), "the hopper has a node");
    crate::children::parenting::set_parent(w, hopper, Some(bx), 0, true, false);
    crate::deployable::ctx::flags(w, hopper)
}

#[test]
fn a_hopper_on_a_flat_box_has_the_standard_mount() {
    let flags = mounted_flags(FLAT_BOX);
    assert_eq!(flags & (rsf_io::hopper::STANDARD_MOUNT | rsf_io::hopper::BARREL_MOUNT), rsf_io::hopper::STANDARD_MOUNT);
}

#[test]
fn a_hopper_on_a_barrel_has_the_barrel_mount() {
    let flags = mounted_flags(BARREL_BOX);
    assert_eq!(flags & (rsf_io::hopper::STANDARD_MOUNT | rsf_io::hopper::BARREL_MOUNT), rsf_io::hopper::BARREL_MOUNT);
}

use std::sync::Arc;

use bevy_ecs::prelude::*;
use serde_json::{Map, Value, json};

use crate::entity::map_spawn::{SceneFields, scene_io_fields};

fn prefab_fields() -> Arc<Map<String, Value>> {
    let Value::Object(m) = json!({"outputs": [{"type": "Electric"}], "inputs": [{"type": "Electric"}], "ioType": "Electric"}) else { unreachable!() };
    Arc::new(m)
}

#[test]
fn a_map_entitys_scene_slot_arrays_replace_the_prefabs() {
    let mut world = World::new();
    let slots = json!({"inputs": [], "outputs": [{"type": "Electric"}, {"type": "Electric"}]});
    let e = world.spawn(SceneFields { io_slots: Some(slots), ..Default::default() }).id();
    let f = scene_io_fields(&world, e, prefab_fields());
    assert_eq!(f["outputs"].as_array().map(Vec::len), Some(2));
    assert_eq!(f["inputs"].as_array().map(Vec::len), Some(0));
    assert_eq!(f["ioType"], "Electric");
}

#[test]
fn without_scene_slots_the_prefabs_fields_stand() {
    let mut world = World::new();
    let e = world.spawn(SceneFields::default()).id();
    let base = prefab_fields();
    assert!(Arc::ptr_eq(&scene_io_fields(&world, e, base.clone()), &base));
}

//! A call that gives `this` its net id (`rsf_vectors::born`): it runs on an empty id register, and the ids it registered
//! are `this`' `net.ID` after it.

use bevy_ecs::prelude::World;
use rsf_vectors::Vector;
use rsf_vectors::born::NET_ID;
use serde_json::{Map, Value};

use crate::entity::NetIds;

fn born(v: &Vector) -> bool {
    v.this().is_some_and(|n| n.id.is_none() && n.v.contains_key(NET_ID))
}

pub fn start(world: &mut World, v: &Vector) {
    if born(v) {
        world.insert_resource(NetIds::default());
    }
}

pub fn given(world: &World, v: &Vector) -> Option<Map<String, Value>> {
    let ids: Vec<u64> = born(v).then(|| world.resource::<NetIds>().registered().collect())?;
    let id = match ids[..] {
        [] => Value::Null,
        [id] => id.into(),
        _ => ids.into(),
    };
    Some(Map::from_iter([(NET_ID.to_owned(), id)]))
}

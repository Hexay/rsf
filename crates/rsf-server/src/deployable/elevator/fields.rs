//! Elevator state paths for the vector harness and watch (`watch::Field`, vanilla names):
//! `Floor`, ElevatorStatic's `StaticTop` (prefab, read-only), `floorPositions`, `ownerElevator`.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::statics::{StaticFloors, StaticOwner};
use super::{Elevator, field, update_state};
use crate::entity::Networkable;
use crate::probe::{V, inventory};
use crate::vector::net_entity;
use crate::watch::Field;

fn id(w: &World, e: Entity) -> Value {
    w.get::<Networkable>(e).map_or(Value::Null, |n| Value::from(n.id.0))
}

inventory::submit! {
    Field {
        path: "Floor",
        read: |w, e| w.get::<Elevator>(e).map(|s| V::Int(s.floor.into())),
        set: Some(|w, e, v| {
            let f = v.as_i64().ok_or("not an int")? as i32;
            update_state(w, e, |s| s.floor = f);
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "StaticTop",
        read: |w, e| super::static_load::is(w, e).then(|| V::Json(field(w, e, "StaticTop").unwrap_or(Value::Bool(false)))),
        set: Some(|w, e, v| {
            let have = field(w, e, "StaticTop").unwrap_or(Value::Bool(false));
            if *v == have { Ok(()) } else { Err(format!("prefab's is {have}")) }
        }),
    }
}

inventory::submit! {
    Field {
        path: "floorPositions",
        read: |w, e| {
            super::static_load::is(w, e).then(|| V::Json(Value::Array(w.get::<StaticFloors>(e).map_or_else(Vec::new, |f| f.0.iter().map(|&x| id(w, x)).collect()))))
        },
        set: Some(|w, e, v| {
            let floors = v.as_array().ok_or("not a list")?.iter().map(|x| net_entity(w, x)?.ok_or_else(|| "a null floor".to_owned())).collect::<Result<Vec<_>, _>>()?;
            if floors.is_empty() {
                w.entity_mut(e).remove::<StaticFloors>();
            } else {
                w.entity_mut(e).insert(StaticFloors(floors));
            }
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "ownerElevator",
        read: |w, e| super::static_load::is(w, e).then(|| V::Json(w.get::<StaticOwner>(e).map_or(Value::Null, |o| id(w, o.0)))),
        set: Some(|w, e, v| {
            match net_entity(w, v)? {
                Some(o) => w.entity_mut(e).insert(StaticOwner(o)),
                None => w.entity_mut(e).remove::<StaticOwner>(),
            };
            Ok(())
        }),
    }
}

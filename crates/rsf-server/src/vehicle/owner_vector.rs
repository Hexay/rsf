//! Vector state paths of a vehicle's owner entry (`crate::watch::Field`): `OwnerEntry`'s fields,
//! the defaults on a vehicle without one.

use bevy_ecs::prelude::*;

use super::OwnerEntry;
use crate::probe::V;
use crate::vector::{FromValue, Json};
use crate::watch::Field;

fn entry(w: &World, e: Entity) -> Option<OwnerEntry> {
    super::is(w, e, "BaseVehicle").then(|| w.get::<OwnerEntry>(e).copied().unwrap_or_default())
}

fn set<T: FromValue>(w: &mut World, e: Entity, v: &Json, f: impl FnOnce(&mut OwnerEntry, T)) -> Result<(), String> {
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    let mut o = entry(w, e).ok_or("not a BaseVehicle")?;
    f(&mut o, x);
    w.entity_mut(e).insert(o);
    Ok(())
}

fn set_creator(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let creator = match v.as_u64() {
        Some(id) => Some(w.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied().ok_or_else(|| format!("net id {id} not built"))?),
        None if v.is_null() => None,
        None => return Err(format!("can't decode {v}")),
    };
    let mut o = entry(w, e).ok_or("not a BaseVehicle")?;
    o.creator = creator;
    w.entity_mut(e).insert(o);
    Ok(())
}

crate::probe::inventory::submit! {
    Field { path: "creatorEntity", read: |w, e| entry(w, e).map(|o| o.creator.map_or(V::Null, |c| V::ent(w, c))), set: Some(set_creator) }
}

crate::probe::inventory::submit! {
    Field {
        path: "safeAreaOrigin",
        read: |w, e| entry(w, e).map(|o| V::from(o.safe_origin)),
        set: Some(|w, e, v| set(w, e, v, |o, x: rsf_physics::Vec3| o.safe_origin = x)),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "safeAreaRadius",
        read: |w, e| entry(w, e).map(|o| V::F32(o.safe_radius)),
        set: Some(|w, e, v| set(w, e, v, |o, x: f32| o.safe_radius = x)),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "spawnTime",
        read: |w, e| entry(w, e).map(|o| V::F32(o.spawn_time)),
        set: Some(|w, e, v| set(w, e, v, |o, x: f32| o.spawn_time = x)),
    }
}

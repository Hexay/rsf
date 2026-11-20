//! The vector harness's view of a turret's (and a SAM's) rsf-io node: `nearbyTurrets` (sorted, as rsf-io's
//! vectors normalize the HashSet), `ensureOutputsUpdated`, `lastPassthroughEnergy` by vanilla
//! name, and the invoker of `ServerInit_Interference`.

use bevy_ecs::prelude::{Entity, World};
use rsf_io::kind::Kind;

use super::IoState;
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, Json, Vector};

/// `turret::server_init_interference` on `this`'s node (node id = net id).
pub fn server_init_interference(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let id = super::node_id(world, e).ok_or("no IO node")?;
    super::turret::server_init_interference(world, id);
    Ok(None)
}

fn nearby(w: &World, e: Entity) -> Option<V> {
    let id = super::node_id(w, e)?;
    let Kind::AutoTurret(k) = &w.resource::<IoState>().io.nodes.get(&id)?.kind else { return None };
    let mut ids = k.nearby.clone();
    ids.sort_unstable();
    Some(V::Json(ids.into_iter().map(Json::from).collect()))
}

fn set_nearby(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let id = super::node_id(w, e).ok_or("no IO node")?;
    let ids: Vec<u64> = v.as_array().ok_or("not a list")?.iter().filter_map(Json::as_u64).collect();
    let mut s = w.resource_mut::<IoState>();
    let Some(Kind::AutoTurret(k)) = s.io.nodes.get_mut(&id).map(|n| &mut n.kind) else { return Err("not a turret node".into()) };
    k.nearby = ids;
    Ok(())
}

inventory::submit! {
    crate::watch::Field { path: "nearbyTurrets", read: nearby, set: Some(set_nearby) }
}

/// A turret's, SAM's or water tank's node field; a sentry has no node, so its field keeps the
/// `IOEntity` default.
fn node_field<T>(w: &World, e: Entity, get: fn(&rsf_io::node::Node) -> T, default: T) -> Option<T> {
    if !["AutoTurret", "SamSite", "WaterTreatmentWaterTank"].iter().any(|t| crate::deployable::ctx::is(w, e, t)) {
        return None;
    }
    let Some(id) = super::node_id(w, e) else { return Some(super::tank_vector::kept_node(w, e).map_or(default, get)) };
    w.resource::<IoState>().io.nodes.get(&id).map(get)
}

fn set_node_field(w: &mut World, e: Entity, f: impl FnOnce(&mut rsf_io::node::Node)) -> Result<(), String> {
    let id = super::node_id(w, e).ok_or("no IO node")?;
    f(w.resource_mut::<IoState>().io.nodes.get_mut(&id).ok_or("no IO node")?);
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "ensureOutputsUpdated",
        read: |w, e| node_field(w, e, |n| n.ensure_outputs_updated, false).map(V::Bool),
        set: Some(|w, e, v| {
            let b = v.as_bool().ok_or("not a bool")?;
            if super::node_id(w, e).is_none() {
                return if b { Err("not settable (no IO node)".into()) } else { Ok(()) };
            }
            set_node_field(w, e, |n| n.ensure_outputs_updated = b)
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "lastPassthroughEnergy",
        read: |w, e| node_field(w, e, |n| n.last_passthrough_energy, -1).map(V::from),
        set: Some(|w, e, v| {
            let x = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or("not an int")?;
            if super::node_id(w, e).is_none() {
                return if x == -1 { Ok(()) } else { Err("not settable (no IO node)".into()) };
            }
            set_node_field(w, e, |n| n.last_passthrough_energy = x)
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "lastEnergy",
        read: |w, e| node_field(w, e, |n| n.last_energy, 0).map(V::from),
        set: Some(|w, e, v| {
            let x = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or("not an int")?;
            if super::node_id(w, e).is_none() {
                return if x == 0 { Ok(()) } else { Err("not settable (no IO node)".into()) };
            }
            set_node_field(w, e, |n| n.last_energy = x)
        }),
    }
}

//! The vector harness's view of a turret's rsf-io node: `nearbyTurrets` by vanilla name (sorted,
//! as rsf-io's vectors normalize the HashSet), and the invoker of `ServerInit_Interference`.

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

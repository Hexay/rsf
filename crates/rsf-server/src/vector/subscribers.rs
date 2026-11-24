//! `net.group.subscribers.Count` on a vector's entity: vanilla's connections watching its network
//! group (NPCNetworking.Tick sends only when there is one). The bench lends that many connections
//! to the group, dropped again by [`release`].

use bevy_ecs::prelude::{Entity, World};

use crate::entity::Networkable;
use crate::entity::groups::Groups;
use crate::net::ConnId;
use crate::probe::{V, inventory};
use crate::watch::Field;

/// The lent connections; past `save_arg`'s viewer conns (`1 << 62` + net id).
const LENT: u64 = 3 << 62;

inventory::submit! {
    Field {
        path: "net.group.subscribers.Count",
        read: |w, e| {
            let g = w.get::<Networkable>(e)?.group?;
            Some(V::Int(w.resource::<Groups>().subscribers(g).len() as i64))
        },
        set: Some(lend),
    }
}

fn lend(world: &mut World, e: Entity, v: &serde_json::Value) -> Result<(), String> {
    let n = v.as_u64().ok_or_else(|| format!("not a count: {v}"))?;
    let g = world.get::<Networkable>(e).ok_or("no Networkable")?.group.ok_or("in no group")?;
    let mut groups = world.resource_mut::<Groups>();
    let have = groups.subscribers(g).len() as u64;
    if have > n {
        return Err(format!("the bench's group {g} has {have} subscribers, vanilla's {n}"));
    }
    (0..n - have).for_each(|k| groups.subscribe(g, ConnId(LENT + k)));
    Ok(())
}

/// Every connection [`lend`] subscribed, out of every group.
pub fn release(world: &mut World) {
    let mut groups = world.resource_mut::<Groups>();
    for k in 0.. {
        let conn = ConnId(LENT + k);
        let gs = groups.groups_of(conn);
        if gs.is_empty() {
            break;
        }
        gs.into_iter().for_each(|g| groups.unsubscribe(g, conn));
    }
}

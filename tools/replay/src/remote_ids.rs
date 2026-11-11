//! `entid <verb> <id>` or an RPC naming an entity the sending client never saw (a bot killing
//! what another spawned out of its view, unlocking another's code lock, hunt-12 s38): the
//! spawning member's `entity.spawn` replies name both ids; else
//! vanilla's id is looked up in the other members' views of vanilla, and ours is the entity of
//! that prefab nearest its position (≤ 2 m) in our world. Without it the kill goes out with
//! vanilla's id and ours keeps the entity (and its colliders).

use bevy_ecs::prelude::World;
use rsf_server::entity::{Networkable, Transform};

use crate::client::{Client, Item};
use crate::view::Ent;

/// How far ours may sit from vanilla's spawn position (`remap::NEAR`).
const NEAR: f32 = 2.0;

/// Teaches `clients[i]` the mapping its next queue item `it` needs, when another client knows it.
pub fn learn(clients: &mut [&mut Client], i: usize, it: Item, world: &mut World) {
    let Some(id) = clients[i].unmapped_target(it) else { return };
    if let Some(ours) = clients.iter().find_map(|c| c.spawned_as(id)) {
        clients[i].learn(id, ours);
        return;
    }
    let Some(ent) = clients.iter().find_map(|c| c.vanilla_entity(id).copied()) else { return };
    if let Some(ours) = nearest(world, id, &ent) {
        clients[i].learn(id, ours);
    }
}

/// Ties (held entities all sit at the origin) go to vanilla's own id (a restored entity), then
/// the lowest: not to the query's archetype order, which any new component reshuffles.
fn nearest(world: &mut World, id: u64, e: &Ent) -> Option<u64> {
    let d2 = |p: [f32; 3]| (0..3).map(|k| (p[k] - e.pos[k]).powi(2)).sum::<f32>();
    world
        .query::<(&Networkable, &Transform)>()
        .iter(world)
        .filter(|(n, _)| n.prefab_id == e.prefab)
        .map(|(n, t)| (n.id.0, d2([t.position.x, t.position.y, t.position.z])))
        .filter(|&(_, d)| d <= NEAR * NEAR)
        .min_by(|a, b| a.1.total_cmp(&b.1).then((a.0 != id).cmp(&(b.0 != id))).then(a.0.cmp(&b.0)))
        .map(|(o, _)| o)
}

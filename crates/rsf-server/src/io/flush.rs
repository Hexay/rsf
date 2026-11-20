//! After each graph call: the graph's flags onto the entities, the dirty side stores written
//! back, then the recorded sends.

use bevy_ecs::prelude::*;
use rsf_io::graph::Send;

use super::{IoState, biofuel, gearbox, liquid};
use crate::deployable::ctx;
use crate::entity::net_cached::with_query;

/// The graph's flags onto the entities (`OnFlagsChanged` runs), then its sends in call order:
/// an EntityFlags message carries the flags as they end, not as they were mid-call.
pub(super) fn flush(world: &mut World, mut s: IoState) {
    let mut sends = std::mem::take(&mut s.io.sends);
    // SendNetworkUpdate* return early while `isLoadingSave`
    if world.contains_resource::<crate::stability::LoadingSave>() {
        sends.clear();
    }
    let changed = changed_flags(world, &mut s);
    let ents: Vec<Option<Entity>> = sends.iter().map(|(id, _)| s.ents.get(id).copied()).collect();
    let liquids = liquid::take_dirty(&mut s);
    let bio = biofuel::take_dirty(&mut s);
    let gears = gearbox::take_dirty(&mut s);
    world.insert_resource(s);
    liquid::write_back(world, liquids);
    biofuel::write_back(world, bio);
    gearbox::write_back(world, gears);
    for (e, new) in changed {
        let old = ctx::flags(world, e);
        ctx::set_local(world, e, new & !old, true);
        ctx::set_local(world, e, old & !new, false);
    }
    for ((_, send), e) in sends.into_iter().zip(ents) {
        let Some(e) = e.filter(|&e| world.get_entity(e).is_ok()) else { continue };
        match send {
            Send::Flags => {
                let f = ctx::flags(world, e);
                crate::guns::broadcast::send_flags(world, e, f);
            }
            Send::Update => ctx::update(world, e),
            Send::Immediate => ctx::update_now(world, e),
        }
    }
}

/// Nodes whose flags differ from their entity's, in net id order. Only nodes whose flags moved
/// since the last flush are compared ([`IoState::synced`]); an entity flag write that skips
/// `mirror_flags` is therefore not reverted to the node's (a full compare over the regress set
/// found none, 2026-11-19).
fn changed_flags(world: &mut World, s: &mut IoState) -> Vec<(Entity, i32)> {
    with_query::<ctx::FlagParts, (), _>(world, |q, world| {
        let q = q.query(world);
        let IoState { io, ents, synced, .. } = s;
        let mut out = Vec::new();
        for n in io.nodes.values() {
            if synced.get(&n.id) == Some(&n.flags) {
                continue;
            }
            let Some(&e) = ents.get(&n.id) else { continue };
            let Ok(p) = q.get(e) else { continue };
            if ctx::flags_of(p) != n.flags {
                out.push((e, n.flags));
            }
            synced.insert(n.id, n.flags);
        }
        if synced.len() > io.nodes.len() {
            synced.retain(|id, _| io.nodes.contains_key(id));
        }
        out
    })
}

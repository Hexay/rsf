//! After each graph call: the graph's flags onto the entities, the dirty side stores written
//! back, then the recorded sends.

use bevy_ecs::prelude::*;
use rsf_io::graph::Send;

use super::{IoState, biofuel, gearbox, liquid, tank};
use crate::deployable::{car_lift, ctx};
use crate::entity::net_cached::with_query;

/// The graph's flags onto the entities (`OnFlagsChanged` runs), then its sends in call order:
/// an EntityFlags message carries the flags as they end, not as they were mid-call.
pub(super) fn flush(world: &mut World, mut s: IoState) {
    let mut sends = std::mem::take(&mut s.io.sends);
    // SendNetworkUpdate* return early while `isLoadingSave`
    if world.contains_resource::<crate::stability::LoadingSave>() {
        sends.clear();
    }
    let touched = s.io.nodes.take_touched();
    let changed = changed_flags(world, &mut s, &touched);
    let ents: Vec<Option<Entity>> = sends.iter().map(|(id, _)| s.ents.get(id).copied()).collect();
    let liquids = liquid::take_dirty(&mut s, &touched);
    let bio = biofuel::take_dirty(&mut s, &touched);
    let gears = gearbox::take_dirty(&mut s, &touched);
    let tanks = tank::take_dirty(&mut s, &touched);
    world.insert_resource(s);
    liquid::write_back(world, liquids);
    biofuel::write_back(world, bio);
    gearbox::write_back(world, gears);
    tank::write_back(world, tanks);
    for (e, new) in changed {
        car_lift::set_graph_flags(world, e, true);
        ctx::replace_local(world, e, new);
        car_lift::set_graph_flags(world, e, false);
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
/// found none, 2026-11-19). A node's flags and its side-store marks (`take_dirty`) only move
/// through a mutable borrow, so `touched` (`Nodes::take_touched`) holds every candidate; one left
/// unresolved (no entity yet) is re-touched for the next flush.
fn changed_flags(world: &mut World, s: &mut IoState, touched: &[u64]) -> Vec<(Entity, i32)> {
    with_query::<ctx::FlagParts, (), _>(world, |q, world| {
        let q = q.query(world);
        let IoState { io, ents, synced, .. } = s;
        let mut out = Vec::new();
        for &id in touched {
            let flags = io.nodes[&id].flags;
            if synced.get(&id) == Some(&flags) {
                continue;
            }
            let Some((e, p)) = ents.get(&id).and_then(|&e| Some((e, q.get(e).ok()?))) else {
                io.nodes.touch(id);
                continue;
            };
            if ctx::flags_of(p) != flags {
                out.push((e, flags));
            }
            synced.insert(id, flags);
        }
        if synced.len() > io.nodes.len() {
            synced.retain(|id, _| io.nodes.contains_key(id));
        }
        out
    })
}

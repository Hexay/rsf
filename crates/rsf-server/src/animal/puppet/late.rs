//! A window's NPCs vanilla spawned inside it (`NpcPin::at`): until then only their ids are known, then they stand
//! where they were first seen, hidden until their first step. Placed at the start, what hunts NPCs found them too soon.

use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::prelude::*;

use super::{Puppets, at, entity, hide};
use crate::entity::saved::LimitNetworking;
use crate::entity::{NetId, NetIds};
use crate::npc::pins::NpcPin;

/// One NPC and its children, parents first.
pub(super) struct Late {
    at: f64,
    parts: Vec<NpcPin>,
}

/// The late ones among `npcs` (parents first), in spawn order.
pub(super) fn of(npcs: &[NpcPin]) -> VecDeque<Late> {
    let mut all: Vec<Late> = Vec::new();
    for p in npcs {
        let Some(at) = p.at else { continue };
        match all.iter_mut().find(|l| l.parts.iter().any(|q| q.uid == p.parent)) {
            Some(l) => l.parts.push(p.clone()),
            None => all.push(Late { at, parts: vec![p.clone()] }),
        }
    }
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    all.into()
}

/// What the recording says of `npcs`' children from their spawn on: limited until vanilla's first send
/// (`Event::Show`), ahead of their parent's group slot.
pub(super) fn dress(world: &mut World, npcs: &[NpcPin]) {
    for c in npcs.iter().filter(|c| c.parent != 0) {
        let Some(e) = entity(world, c.uid) else { continue };
        if c.first.is_some() {
            world.entity_mut(e).insert(LimitNetworking);
        }
        if c.ahead.first().is_some_and(|a| a.1) {
            world.entity_mut(e).insert(crate::npc::AheadOfParent);
        }
    }
}

/// Each frame, before the steps: the NPCs vanilla spawned in it.
pub(super) fn spawn_due(world: &mut World, start: Duration) {
    let in_frame = crate::clocks::grid::due_in_frame(world);
    while let Some(t) = world.resource::<Puppets>().spawns.front().map(|l| at(start, l.at)) {
        // Gotcha: the record is written as Spawn ends, after what it sent: the frame's start, stepping on the grid or not.
        let frame = world.get_resource::<crate::clocks::grid::FrameGrid>().and_then(|g| g.floor(t));
        if !in_frame(frame.unwrap_or(t)) {
            return;
        }
        let Some(l) = world.resource_mut::<Puppets>().spawns.pop_front() else { return };
        let last = world.resource::<NetIds>().last();
        for e in crate::npc::spawn::place(world, &l.parts) {
            crate::entity::child_colliders::add(world, e);
        }
        world.resource_mut::<NetIds>().rewind(last);
        dress(world, &l.parts);
        if let Some(e) = l.parts.first().and_then(|p| entity(world, p.uid)) {
            hide(world, e);
        }
    }
}

/// Puppet `e`, created now where a viewer first saw it: out of sight until then when its recorded birth was in another group.
/// Before its first group, so nothing is sent.
/// Gotcha: a first sighting later than its birth doesn't tell: a viewer's first send of a near one can take 0.7 s (relations-corpse-r36).
pub fn limit_unseen(world: &mut World, e: Entity) {
    let Some(uid) = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0) else { return };
    let Some(p) = world.get_resource::<Puppets>() else { return };
    let step = |ev: &super::Event| if let super::Event::Step(s) = ev { Some(s.group) } else { None };
    let Some(Some(seen)) = p.list.iter().filter(|a| a.uid == uid).find_map(|a| a.events.iter().find_map(|(_, ev)| step(ev))) else { return };
    let Some(born) = crate::animal::shadow::born(world, uid) else { return };
    let live = world.resource::<crate::config::ServerConfig>().ai.live && crate::animal::brain::drives_pinned(world, e);
    if !live && crate::entity::regroup::cell_at(world, e, born) != seen {
        world.entity_mut(e).insert(LimitNetworking);
    }
}

/// Ours spawns the late NPC `id` itself: its pin places nothing and its ids are free; whether it was one.
pub fn withdraw(world: &mut World, id: NetId, prefab: u32) -> bool {
    let Some(mut p) = world.get_resource_mut::<Puppets>() else { return false };
    let root = |l: &Late| l.parts.first().is_some_and(|r| r.uid == id.0 && r.prefab == prefab);
    let Some(l) = p.spawns.iter().position(root).and_then(|i| p.spawns.remove(i)) else { return false };
    let mut ids = world.resource_mut::<NetIds>();
    crate::npc::spawn::ids_of(&l.parts).into_iter().for_each(|i| ids.forget(i));
    true
}

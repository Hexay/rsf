//! `Frog.NavTarget`: `FrogFSM.OnTicked` sets it to the agent's destination, a changed one goes out
//! as sync var 1. The critter's [`super::critter::Part`] holds it; `NetOnly` its bytes to send.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_ai::animal::critter_fsm::{self, FrogEnv};
use rsf_ai::animal::water::FrogSync;
use rsf_ai::livestock::sync::SyncQueue;
use rsf_ai::math::V3;

use super::Parts;
use super::host::Host;
use crate::entity::sync_vars::{self, NetOnly};

/// A frog's sync vars and the ids its tick queued, in order.
#[derive(Debug, Clone, Default)]
pub(crate) struct Frog {
    sync: FrogSync,
    queued: Vec<u8>,
}

struct Ids<'a>(&'a mut Vec<u8>);

impl SyncQueue for Ids<'_> {
    fn queue_sync_var(&mut self, id: u8) {
        self.0.push(id);
    }
}

/// `AnimalName` (id 0, never queued by a frog) then `NavTarget`.
fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    let at = b.len().checked_sub(12)?;
    Some(vec![0..at, at..b.len()])
}

fn bytes(s: &FrogSync) -> NetOnly {
    NetOnly(s.nav_target.iter().flat_map(|f| f.to_le_bytes()).collect())
}

/// A new brain's frog part, its bytes on `e`; `None` when `e` is no `Frog`.
pub(super) fn attach(world: &mut World, e: Entity) -> Option<Frog> {
    if !crate::deployable::ctx::is(world, e, "Frog") {
        return None;
    }
    let f = Frog::default();
    world.entity_mut(e).insert(bytes(&f.sync));
    Some(f)
}

/// The vars `parts`' tick queued and their bytes, the marks cleared.
pub(super) fn take_queued(parts: &mut Parts) -> Option<(NetOnly, Vec<u8>)> {
    let f = parts.critter.as_mut()?.frog.as_mut()?;
    let ids = std::mem::take(&mut f.queued);
    (!ids.is_empty()).then(|| (bytes(&f.sync), ids))
}

pub(super) fn queue(world: &mut World, e: Entity, (net, ids): (NetOnly, Vec<u8>)) {
    world.entity_mut(e).insert(net);
    for id in ids {
        sync_vars::queue(world, e, id, layout);
    }
}

impl Host {
    pub(super) fn frog_ticked(&mut self) {
        if self.parts.critter.as_ref().is_some_and(|c| c.frog.is_some()) && self.parts.agent.is_some() {
            critter_fsm::frog_on_ticked(self);
        }
    }
}

impl FrogEnv for Host {
    fn agent_destination_ws(&mut self) -> V3 {
        self.parts.agent.as_ref().map_or(self.pose.0, rsf_ai::agent::Agent::destination_recast)
    }

    fn set_nav_target(&mut self, target: V3) {
        if let Some(f) = self.parts.critter.as_mut().and_then(|c| c.frog.as_mut()) {
            f.sync.set_nav_target_ws(&mut Ids(&mut f.queued), target);
        }
    }
}

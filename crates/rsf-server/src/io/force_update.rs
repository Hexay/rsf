//! IOEntity.Init's `Invoke(MarkDirtyForceUpdateOutputs, Random.Range(1f, 1f))` for a root:
//! under lockstep (or the fresh fill it starts on) the one-shot runs on its `InvokeHandler`
//! (`entity::invoke_lockstep`), not rsf-io's.
//! Gotcha: the draw stays on the graph's stream. Vanilla's census (det-rand.jsonl) has no
//! IOEntity.Init draws, so a lent draw would take another site's census draw.

use bevy_ecs::prelude::*;

use super::{IoState, with_io};
use crate::entity::invoke::{self, Invoke};
use crate::entity::{invoke_handler, invoke_lockstep};

pub const METHOD: &str = "IOEntity.MarkDirtyForceUpdateOutputs";

/// `Init` (rsf-io `virt::init`) on node `id`, then [`carry`].
pub fn init(world: &mut World, id: u64) {
    with_io(world, |io| rsf_io::virt::init(io, id));
    carry(world, id);
}

/// The one-shot `Init` just queued on rsf-io's handler, moved to lockstep's.
pub fn carry(world: &mut World, id: u64) {
    if !invoke_lockstep::on_handler(world) {
        return;
    }
    let Some(e) = world.get_resource::<IoState>().and_then(|s| s.ents.get(&id).copied()) else { return };
    let Some(t) = with_io(world, |io| io.take_queued(id, rsf_io::conn::FORCE_UPDATE)) else { return };
    if world.contains_resource::<invoke_handler::InvokeHandler>() {
        invoke_handler::invoke_randomized(world, e, METHOD, t, -1.0, 0.0);
    } else {
        invoke::schedule(world, e, Invoke::ForceUpdateOutputs, t);
    }
}

/// The carried one-shot's run.
pub fn run(world: &mut World, e: Entity) {
    if let Some(id) = super::node_id(world, e) {
        with_io(world, |io| rsf_io::base::mark_dirty_force_update_outputs(io, id));
    }
}

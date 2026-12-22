//! IOEntity.Init's `Invoke(MarkDirtyForceUpdateOutputs, Random.Range(1f, 1f))` for a root:
//! under lockstep (or the fresh fill it starts on) the one-shot runs on its `InvokeHandler`
//! (`entity::invoke_lockstep`), not rsf-io's.
//! Gotcha: the draw is on lockstep's stream only once it runs (a spawn after the start frame:
//! vanilla's det-rand.jsonl has those, boot's are pinned); otherwise the graph's own stream.
//! TODO(exact): replays keep the graph's stream though vanilla's rand.jsonl holds the site.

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
    let Some(t) = with_io(world, |io| io.take_queued(id, rsf_io::conn::FORCE_UPDATE)).map(|a| a.initial) else { return };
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

pub const XOR_DELAYED: &str = "XORSwitch.UpdateFlags_Delayed";

/// The one-shots [`carry_queued`] moves: rsf-io's name, the handler's.
const CARRIED: [(&str, &str); 2] =
    [(rsf_io::gates::UPDATE_FLAGS_DELAYED, XOR_DELAYED), (rsf_io::liquid::UPDATE_DRAIN_AMOUNT, super::spawn_invokes::DRAIN)];

/// The 0.1 s one-shots rsf-io just queued (XORSwitch.UpdateFromInput's first-input UpdateFlags_Delayed,
/// LiquidContainer.UpdateOutputs' UpdateDrainAmount), moved in queue order to lockstep's `InvokeHandler`,
/// where vanilla lists them with every other invoke.
/// TODO(exact): rsf-io's `IsInvoking` guard no longer sees a carried XOR one (a ResetState within 0.1 s).
pub fn carry_queued(world: &mut World) {
    if !world.contains_resource::<invoke_handler::InvokeHandler>() {
        return;
    }
    let Some(mut s) = world.get_resource_mut::<IoState>() else { return };
    let s = &mut *s;
    let method = |name: &str| CARRIED.iter().find(|c| c.0 == name).map(|c| c.1);
    let taken = s.io.take_queued_where(|a| method(&a.name).is_some() && s.ents.contains_key(&a.id));
    let rows: Vec<_> = taken.into_iter().filter_map(|a| Some((*s.ents.get(&a.id)?, method(&a.name)?, a.initial))).collect();
    for (e, method, initial) in rows {
        invoke_handler::invoke_randomized(world, e, method, initial, -1.0, 0.0);
    }
}

/// The carried `UpdateFlags_Delayed`'s run.
pub fn run_xor_delayed(world: &mut World, e: Entity) {
    if let Some(id) = super::node_id(world, e) {
        with_io(world, |io| rsf_io::gates::xor_update_flags(io, id, true));
    }
}

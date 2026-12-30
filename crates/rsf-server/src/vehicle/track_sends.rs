//! A pinned snapshot step is a capture of vanilla's `SendNetworkUpdate`; when ours' own send of
//! that body (a mount's flags) just went out, or still waits in the queue of the viewer the
//! snapshot went to, the step is that send's delivery, not another one.

use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;

use crate::entity::{NetworkDirty, Networkable};
use crate::sim::SimTime;

/// Seconds after ours' own send within which a step is its delivery, for one no queue holds any more: sent at
/// once, or drained by ours before the step's stamp (helispawn-s27's horse mounts: 0.6 to 40 ms).
const DELIVERY: f32 = 0.05;

/// Sim time of a tracked body's last `SendNetworkUpdate` not made by a step.
#[derive(Component, Debug, Default)]
pub struct OwnSend(Option<f32>);

/// `NetworkDirty`'s insert hook (`SendNetworkUpdate`): stamps a tracked body's send; the
/// save cache is cleared.
pub fn on_dirty(mut world: DeferredWorld, ctx: HookContext) {
    if let Some(n) = world.get::<Networkable>(ctx.entity) {
        crate::animal::brain::livestock_save_cache::cleared(world.id(), n.id.0);
        crate::persist::boot_cache::cleared(world.id(), n.id.0);
    }
    let Some(now) = world.get_resource::<SimTime>().map(SimTime::seconds) else { return };
    if let Some(mut o) = world.get_mut::<OwnSend>(ctx.entity) {
        o.0 = Some(now);
    }
}

/// `SendNetworkUpdateImmediate` stamps a tracked body too: it never inserts `NetworkDirty`
/// (tapclock-loottags-s22's lead: a step 17 ms after SetLeading's own snapshot).
pub fn on_immediate(world: &mut World, e: Entity) {
    let Some(now) = world.get_resource::<SimTime>().map(SimTime::seconds) else { return };
    if let Some(mut o) = world.get_mut::<OwnSend>(e) {
        o.0 = Some(now);
    }
}

/// Whether ours' update of `e` still waits for `viewer` (userid; 0 unknown).
fn queued_for(world: &World, e: Entity, viewer: u64) -> bool {
    let sub = crate::entity::admission::viewer_of(world, viewer).and_then(|v| world.get::<crate::entity::groups::Subscriber>(v));
    sub.zip(world.get::<Networkable>(e)).is_some_and(|(s, n)| s.update_queue.contains(&n.id))
}

/// A step's `SendNetworkUpdate`, unless ours' own send is the one it captured. `viewer`: the player the snapshot
/// went to (accept-everyday-v8a #27: a released crate's update reached its second viewer 0.27 s after the release).
pub fn step_send(world: &mut World, e: Entity, viewer: u64) {
    let now = world.resource::<SimTime>().seconds();
    let own = world.get::<OwnSend>(e).and_then(|o| o.0).is_some_and(|t| now - t <= DELIVERY);
    if !own && !queued_for(world, e, viewer) {
        world.entity_mut(e).insert(NetworkDirty);
    }
    if let Some(mut o) = world.get_mut::<OwnSend>(e) {
        o.0 = None;
    }
}

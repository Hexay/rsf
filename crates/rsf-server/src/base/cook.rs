//! The oven cook loop: `BaseOvenWorkQueue.RunJob` over the queued ovens each frame
//! (`rsf_deploy::ovens::run_job`: 0.5 s cook steps, visual food), and the heartbeat's purge of
//! the items an oven removed.

use bevy_ecs::prelude::*;

use super::oven::Oven;
use super::oven_model::with_model;
use crate::entity::Networkable;

pub use super::oven_items::{mark_looters, move_into, on_added, on_taken, touch};

/// port: BaseOvenWorkQueue.RunJob — every frame, each queued oven in net id order.
#[crate::probe::hit]
pub fn tick(world: &mut World) {
    let mut due: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Oven), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, _, o)| o.queued).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    due.sort_unstable();
    for (_, e) in due {
        if world.get::<Oven>(e).is_some_and(|o| o.queued) {
            with_model(world, e, |env, o| rsf_deploy::ovens::run_job(env, o));
        }
    }
}

/// port: ItemManager.DoRemoves for an oven's removed items (`OnItemAddedOrRemoved(item, false)`).
#[crate::probe::hit]
pub fn purge(world: &mut World, e: Entity) {
    with_model(world, e, |env, o| rsf_deploy::ovens::purge(env, o));
}

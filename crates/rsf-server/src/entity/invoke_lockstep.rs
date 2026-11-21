//! The `entity::invoke` kinds that run on lockstep's `InvokeHandler` instead: queued there when
//! it exists, else on ours' clock; [`take_start_rows`] moves the ones ours' clock holds when the
//! handler starts (a fresh fill's, a loaded save's) onto its start list.

use bevy_ecs::prelude::*;

use super::invoke::{self, Invoke, Invokes};
use super::invoke_handler::{self, InvokeAction, InvokeHandler, Key};
use crate::determinism::boot_queue::{self, Row};

pub const SEND_ITEM_UPDATE: &str = "WorldItem.SendItemUpdate";
pub const SEND_SYNC_VARS: &str = "BaseEntity.SendPackedSyncVarQueue";

/// The handler's method for `kind`, when it runs there.
fn method(kind: Invoke) -> Option<&'static str> {
    match kind {
        Invoke::SpawnLoot(c) => Some(c.action),
        Invoke::SendItemUpdate => Some(SEND_ITEM_UPDATE),
        Invoke::ForceUpdateOutputs => Some(crate::io::force_update::METHOD),
        Invoke::SendSyncVars => Some(SEND_SYNC_VARS),
        _ => None,
    }
}

/// Whether lockstep's handler runs the invokes queued now: it exists, or a fresh boot is filling
/// the world it will start on.
pub fn on_handler(world: &World) -> bool {
    world.contains_resource::<InvokeHandler>() || boot_queue::is_open(world)
}

/// `Invoke(SendItemUpdate, 0.1)` unless pending (`WorldItem.DoItemNetworking`'s
/// `_isInvokingSendItemUpdate`).
pub fn send_item_update(world: &mut World, e: Entity) {
    if world.contains_resource::<InvokeHandler>() {
        if !invoke_handler::is_invoking(world, e, SEND_ITEM_UPDATE) {
            invoke_handler::invoke_randomized(world, e, SEND_ITEM_UPDATE, 0.1, -1.0, 0.0);
        }
    } else {
        invoke::schedule(world, e, Invoke::SendItemUpdate, 0.1);
    }
}

/// `WarmupSyncVars`' `Invoke(SendPackedSyncVarQueue, 0.0333)` unless pending.
pub fn send_sync_vars(world: &mut World, e: Entity) {
    if world.contains_resource::<InvokeHandler>() {
        if !invoke_handler::is_invoking(world, e, SEND_SYNC_VARS) {
            invoke_handler::invoke_randomized(world, e, SEND_SYNC_VARS, super::sync_vars::SEND_DELAY, -1.0, 0.0);
        }
    } else if invoke::due_at(world, e, Invoke::SendSyncVars).is_none() {
        invoke::schedule(world, e, Invoke::SendSyncVars, super::sync_vars::SEND_DELAY);
    }
}

/// The handled kinds ours' clock holds as lockstep starts, as one-shot start-list rows due when
/// they would have run. A refresh countdown's entry stays as its record (`loot::refresh_clock`),
/// parked; the rest leave ours' clock.
pub fn take_start_rows(world: &mut World) -> Vec<Row> {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let pending: Vec<(Entity, f32, Invoke, &'static str)> = world
        .query::<(Entity, &Invokes)>()
        .iter(world)
        .flat_map(|(e, inv)| inv.0.iter().filter_map(move |&(at, k)| Some((e, at, k, method(k)?))))
        .collect();
    let mut rows = Vec::new();
    for (e, at, kind, method) in pending {
        let Some(id) = world.get::<super::Networkable>(e).map(|n| n.id.0) else { continue };
        if matches!(kind, Invoke::SpawnLoot(_)) {
            invoke::schedule(world, e, kind, f32::INFINITY);
        } else {
            invoke::cancel(world, e, kind);
        }
        let a = InvokeAction { key: Key { sender: e, method }, id, initial: at - now, repeat: -1.0, random: 0.0 };
        rows.extend(boot_queue::row(world, a));
    }
    rows
}

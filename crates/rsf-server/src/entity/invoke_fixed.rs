//! Vanilla's `InvokeHandlerFixedTime` under `+rsf.lockstep`: `InvokeHandlerBase` again, its own
//! list on `Time.fixedTime`, run in `LateUpdate` after `InvokeHandler`'s (`super::invoke_tick`).
//! Its senders: `ToggleNetworkPositionTick` of a `PositionTickFixedTime` prefab (BaseVehicle,
//! Drone, PlayerCorpse, TimedExplosive, …) queues `InvokeRepeatingFixedTime(NetworkPositionTick)`.
//! Cadence only: no jitter, and the tick's sends stay ours' own (vehicle tracks, item physics).

use bevy_ecs::prelude::*;

use super::invoke_handler::{InvokeAction, InvokeHandler, Key};
use super::invoke_tick::Handler;
use crate::determinism::boot_queue::{Row, row};

/// `InvokeRepeatingFixedTime`'s time and repeat.
const STEP: f32 = 0.01;

#[derive(Resource, Debug, Default)]
pub struct InvokeHandlerFixedTime(InvokeHandler);

impl Handler for InvokeHandlerFixedTime {
    const CENSUS: bool = false;
    fn list(&self) -> &InvokeHandler {
        &self.0
    }
    fn list_mut(&mut self) -> &mut InvokeHandler {
        &mut self.0
    }
    fn time(world: &World) -> f32 {
        crate::clocks::fixed::fixed_time(world)
    }
}

fn action(world: &World, sender: Entity, method: &'static str) -> Option<InvokeAction> {
    let id = world.get::<super::Networkable>(sender)?.id.0;
    Some(InvokeAction { key: Key::named(sender, method), id, initial: STEP, repeat: STEP, random: 0.0 })
}

/// Whether `e`'s prefab runs `NetworkPositionTick` on this handler (`syncPosition`,
/// `PositionTickRate >= 0`, `PositionTickFixedTime`).
fn ticks_fixed(world: &World, e: Entity) -> bool {
    let Some(net) = world.get::<super::Networkable>(e) else { return false };
    world.resource::<crate::truth::Prefabs>().get(net.prefab_id).and_then(|p| p.position_tick).is_some_and(|(rate, fixed)| rate >= 0.0 && fixed)
}

#[crate::probe::hit]
/// port: FacepunchBehaviour.InvokeRepeatingFixedTime — queued under lockstep; nothing otherwise.
pub fn invoke_repeating_fixed_time(world: &mut World, sender: Entity, method: &'static str) {
    let Some(a) = action(world, sender, method) else { return };
    if let Some(mut h) = world.get_resource_mut::<InvokeHandlerFixedTime>() {
        h.0.queue_add(a);
    }
}

#[crate::probe::hit]
/// port: FacepunchBehaviour.CancelInvokeFixedTime
pub fn cancel_invoke_fixed_time(world: &mut World, sender: Entity, method: &'static str) {
    let Some(mut h) = world.get_resource_mut::<InvokeHandlerFixedTime>() else { return };
    if let Some(a) = h.0.listed(Key::named(sender, method)) {
        h.0.queue_remove(a);
    }
}

/// BaseEntity.ServerInit's `ToggleNetworkPositionTick` for a fixed-time prefab spawned after the
/// start list exists (the boot's own are [`install_start`]'s).
pub fn server_init(world: &mut World, e: Entity) {
    if ticks_fixed(world, e) {
        invoke_repeating_fixed_time(world, e, crate::npc::poses::NPT);
    }
}

/// The start frame's list: every fixed-time ticker's NetworkPositionTick in canonical order, due
/// `phase × 0.01` (tools/tap InvokeOrder normalizes this handler's list as `InvokeHandler`'s).
pub fn install_start(world: &mut World) {
    let senders: Vec<Entity> = world.query_filtered::<Entity, With<super::Networkable>>().iter(world).collect();
    let rows: Vec<Row> = senders
        .into_iter()
        .filter(|&e| ticks_fixed(world, e))
        .filter_map(|e| action(world, e, crate::npc::poses::NPT))
        .filter_map(|a| row(world, a))
        .collect();
    let mut h = InvokeHandlerFixedTime::default();
    insert_phased(&mut h.0, rows);
    world.insert_resource(h);
}

/// Boot's adds queued after [`install_start`] (`initial_spawn`), phased in as
/// `boot_queue::phase_queued_repeats` does `InvokeHandler`'s.
pub fn phase_queued(world: &mut World) {
    let Some(taken) = world.get_resource_mut::<InvokeHandlerFixedTime>().map(|mut h| h.0.take_queued(|_| true)) else { return };
    let rows: Vec<Row> = taken.into_iter().filter_map(|a| row(world, a)).collect();
    insert_phased(&mut world.resource_mut::<InvokeHandlerFixedTime>().0, rows);
}

fn insert_phased(h: &mut InvokeHandler, mut rows: Vec<Row>) {
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, site, a) in rows {
        let due = crate::determinism::start::phase(&site) * a.repeat;
        tracing::debug!(target: "lockstep", "start invoke {} {due} {site} {}", a.key.method, a.id);
        h.insert(a, due);
    }
}

/// [`super::invoke_handler::apply_adds_now`]'s half for this handler.
pub(super) fn apply_adds_now(world: &mut World) {
    let time = InvokeHandlerFixedTime::time(world);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandlerFixedTime>() {
        h.0.apply_adds(time);
    }
}

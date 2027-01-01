//! Vanilla's `InvokeHandlerFixedTime`: `InvokeHandlerBase` again, its own list on `Time.fixedTime`,
//! run in `LateUpdate` after `InvokeHandler`'s (`super::invoke_tick`). Without `+rsf.lockstep` it starts
//! with its first add and never holds a `NetworkPositionTick` (`item_physics::net_position`'s clock).
//! Its senders: `ToggleNetworkPositionTick` of a `PositionTickFixedTime` prefab (BaseVehicle,
//! Drone, PlayerCorpse, TimedExplosive, …) queues `InvokeRepeatingFixedTime(NetworkPositionTick)`.
//! Cadence only: no jitter, and the tick's sends stay ours' own (vehicle tracks, item physics).

use bevy_ecs::prelude::*;

use super::invoke_handler::{InvokeAction, InvokeHandler, Key};
use super::invoke_tick::Handler;
use crate::determinism::boot_queue::{Row, row};

/// `InvokeRepeatingFixedTime`'s time and repeat.
const STEP: f32 = 0.01;

/// `list`, plus whether the singleton exists (the first add's `CreateInstance`) and has had
/// tools/tap InvokeOrder's one normalize, at its first DoTick.
#[derive(Resource, Debug, Default)]
pub struct InvokeHandlerFixedTime {
    list: InvokeHandler,
    created: bool,
    normalized: bool,
}

impl Handler for InvokeHandlerFixedTime {
    const CENSUS: bool = false;
    fn list(&self) -> &InvokeHandler {
        &self.list
    }
    fn list_mut(&mut self) -> &mut InvokeHandler {
        &mut self.list
    }
    fn time(world: &World) -> f32 {
        crate::clocks::fixed::fixed_time(world)
    }
    fn normalize(world: &mut World, time: f32) {
        let mut h = world.resource_mut::<Self>();
        if std::mem::replace(&mut h.normalized, true) {
            return;
        }
        let taken = std::mem::take(&mut h.list);
        let (mut rows, mut unplaced) = (Vec::new(), Vec::new());
        for (a, due) in taken.listed_all() {
            match row(world, a) {
                Some(r) => rows.push(r),
                None => unplaced.push((a, due)),
            }
        }
        // the queues are empty here: LateUpdate just applied both
        let mut h = world.resource_mut::<Self>();
        insert_phased(&mut h.list, rows, time);
        // TODO(exact): a sender ours can't place keeps the tail and its due
        unplaced.into_iter().for_each(|(a, due)| h.list.insert(a, due));
    }
}

/// Whether the singleton exists.
pub(super) fn created(world: &World) -> bool {
    world.get_resource::<InvokeHandlerFixedTime>().is_some_and(|h| h.created)
}

/// `IsInvokingFixedTime(method)`
pub fn invoking(world: &World, e: Entity, method: &'static str) -> bool {
    world.get_resource::<InvokeHandlerFixedTime>().is_some_and(|h| h.list.is_invoking(e, method))
}

/// Whether this handler runs `e`'s `NetworkPositionTick`.
pub fn ticks(world: &World, e: Entity) -> bool {
    invoking(world, e, crate::npc::poses::NPT)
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
/// port: FacepunchBehaviour.InvokeRepeatingFixedTime
pub fn invoke_repeating_fixed_time(world: &mut World, sender: Entity, method: &'static str) {
    let Some(a) = action(world, sender, method) else { return };
    // `normalized`: only a recorded list was
    let mut h = world.get_resource_or_insert_with(|| InvokeHandlerFixedTime { normalized: true, ..Default::default() });
    h.created = true;
    h.list.queue_add(a);
}

#[crate::probe::hit]
/// port: FacepunchBehaviour.CancelInvokeFixedTime
pub fn cancel_invoke_fixed_time(world: &mut World, sender: Entity, method: &'static str) {
    let Some(mut h) = world.get_resource_mut::<InvokeHandlerFixedTime>() else { return };
    if let Some(a) = h.list.listed(Key::named(sender, method)) {
        h.list.queue_remove(a);
    }
}

/// BaseEntity.ServerInit's `ToggleNetworkPositionTick` for a fixed-time prefab spawned after the
/// start list exists (the boot's own are [`install_start`]'s).
pub fn server_init(world: &mut World, e: Entity) {
    // lockstep's list exists from its start frame on
    if world.contains_resource::<InvokeHandlerFixedTime>() && crate::determinism::lockstep_on(world) && ticks_fixed(world, e) {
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
    // TODO(exact): a handler boot created whose every sender is gone by the start frame counts as never created
    let boot = !rows.is_empty();
    let mut h = InvokeHandlerFixedTime { list: InvokeHandler::default(), created: boot, normalized: boot };
    insert_phased(&mut h.list, rows, 0.0);
    world.insert_resource(h);
}

/// Boot's adds queued after [`install_start`] (`initial_spawn`), phased in as
/// `boot_queue::phase_queued_repeats` does `InvokeHandler`'s.
pub fn phase_queued(world: &mut World) {
    let Some(taken) = world.get_resource_mut::<InvokeHandlerFixedTime>().map(|mut h| h.list.take_queued(|_| true)) else { return };
    let rows: Vec<Row> = taken.into_iter().filter_map(|a| row(world, a)).collect();
    let mut h = world.resource_mut::<InvokeHandlerFixedTime>();
    h.normalized |= !rows.is_empty();
    insert_phased(&mut h.list, rows, 0.0);
}

fn insert_phased(h: &mut InvokeHandler, mut rows: Vec<Row>, now: f32) {
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, site, a) in rows {
        let due = now + crate::determinism::start::phase(&site) * a.repeat;
        tracing::debug!(target: "lockstep", "start invoke {} {due} {site} {}", a.key.method, a.id);
        h.insert(a, due);
    }
}

/// [`super::invoke_handler::apply_adds_now`]'s half for this handler.
pub(super) fn apply_adds_now(world: &mut World) {
    let time = InvokeHandlerFixedTime::time(world);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandlerFixedTime>() {
        h.list.apply_adds(time);
    }
}

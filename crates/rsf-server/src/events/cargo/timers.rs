//! CargoShip's and the harbor cranes' `Invoke`/`InvokeRepeating`s: on the lockstep `InvokeHandler` when there is one
//! (vanilla's LateUpdate order: a 0 s invoke queued by a running one waits a frame), else on
//! `entity::invoke` with the repeats rescheduled before each run.

use bevy_ecs::prelude::*;

use crate::entity::invoke::{Invoke, schedule};
use crate::entity::invoke_handler::{self, InvokeHandler};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    FindInitialNode,
    StartEgress,
    DelayedDestroy,
    RespawnLoot,
    PlayHorn,
    UpdateRadiation,
    LeaveHarbor,
    PreHarborLeaveHorn,
    CraneCountdownDelay,
    CraneProcessMovement,
    BuildingCheck,
}

const ALL: [Timer; 11] = [
    Timer::BuildingCheck,
    Timer::FindInitialNode,
    Timer::StartEgress,
    Timer::DelayedDestroy,
    Timer::RespawnLoot,
    Timer::PlayHorn,
    Timer::UpdateRadiation,
    Timer::LeaveHarbor,
    Timer::PreHarborLeaveHorn,
    Timer::CraneCountdownDelay,
    Timer::CraneProcessMovement,
];

impl Timer {
    /// The invoke's vanilla `Type.Method` (PreHarborLeaveHorn is `PlayHorn` under its own key).
    pub fn method(self) -> &'static str {
        match self {
            Self::FindInitialNode => "CargoShip.FindInitialNode",
            Self::StartEgress => "CargoShip.StartEgress",
            Self::DelayedDestroy => "CargoShip.DelayedDestroy",
            Self::RespawnLoot => "CargoShip.RespawnLoot",
            Self::PlayHorn => "CargoShip.PlayHorn",
            Self::UpdateRadiation => "CargoShip.UpdateRadiation",
            Self::LeaveHarbor => "CargoShip.LeaveHarbor",
            Self::PreHarborLeaveHorn => "CargoShip.PreHarborLeaveHorn",
            Self::CraneCountdownDelay => "HarborCraneContainerPickup.CountdownDelay",
            Self::CraneProcessMovement => "HarborCraneContainerPickup.ProcessCraneMovement",
            Self::BuildingCheck => "CargoShip.BuildingCheck",
        }
    }

    fn from_method(m: &str) -> Option<Self> {
        ALL.into_iter().find(|t| t.method() == m)
    }
}

/// The repeating invokes' periods (production only).
#[derive(Component, Debug, Clone, Default)]
struct Repeats(Vec<(Timer, f32)>);

/// `Invoke(t, delay)`.
pub fn timer(world: &mut World, e: Entity, t: Timer, delay: f32) {
    invoke(world, e, t, delay, -1.0);
}

/// `InvokeRepeating(t, first, period)`.
pub fn repeating(world: &mut World, e: Entity, t: Timer, first: f32, period: f32) {
    invoke(world, e, t, first, period);
}

fn invoke(world: &mut World, e: Entity, t: Timer, initial: f32, repeat: f32) {
    if world.contains_resource::<InvokeHandler>() {
        return invoke_handler::invoke_randomized(world, e, t.method(), initial, repeat, 0.0);
    }
    let mut r = world.get::<Repeats>(e).cloned().unwrap_or_default();
    r.0.retain(|(k, _)| *k != t);
    if repeat >= 0.0 {
        r.0.push((t, repeat));
    }
    world.entity_mut(e).insert(r);
    schedule(world, e, Invoke::Event(crate::events::Timer::Cargo(t)), initial);
}

/// `IsInvoking(t)`.
pub fn is_invoking(world: &World, e: Entity, t: Timer) -> bool {
    if world.contains_resource::<InvokeHandler>() {
        return invoke_handler::is_invoking(world, e, t.method());
    }
    crate::entity::invoke::due_at(world, e, Invoke::Event(crate::events::Timer::Cargo(t))).is_some()
}

/// `CancelInvoke(t)`: queued for removal on lockstep's handler.
pub fn cancel(world: &mut World, e: Entity, t: Timer) {
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        let key = invoke_handler::Key::named(e, t.method());
        h.queue_remove(invoke_handler::InvokeAction { key, id: 0, initial: 0.0, repeat: -1.0, random: 0.0 });
    }
    crate::entity::invoke::cancel(world, e, Invoke::Event(crate::events::Timer::Cargo(t)));
    if let Some(mut r) = world.get_mut::<Repeats>(e) {
        r.0.retain(|(k, _)| *k != t);
    }
}

/// `entity::invoke`'s run: a repeat is rescheduled first, as DoTick does.
pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    if let Some(&(_, period)) = world.get::<Repeats>(e).and_then(|r| r.0.iter().find(|(k, _)| *k == t)) {
        schedule(world, e, Invoke::Event(crate::events::Timer::Cargo(t)), period);
    }
    super::run(world, e, t);
}

/// The lockstep handler's run of a `CargoShip.*` invoke; false for other methods.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    Timer::from_method(method).is_some_and(|t| {
        super::run(world, e, t);
        true
    })
}

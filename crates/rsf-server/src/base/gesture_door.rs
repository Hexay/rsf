//! What opening does beyond `Door`: `GestureDoor` (the bar doors) is pushed or kicked, the leaves following the
//! gesture after a delay; `DoorOneWayHandOpen` closes itself.

use bevy_ecs::prelude::*;

use super::door_model::{DoorState, fields};
use super::flags::{self, OPEN};
use crate::entity::invoke::Invoke;
use crate::entity::{invoke_lockstep, network};
use crate::notify::gesture::{self, Source};
use crate::truth::base_fields::DoorFields;
use crate::truth::gestures::GestureConfig;

/// `ServerKick` (`MaxDistance(3)`).
pub const RPC_SERVER_KICK: u32 = 872_065_295;

/// The one-shot invokes of doors and what sits on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorTimer {
    DelayedOpening,
    /// `DoorOneWayHandOpen`'s `Invoke(CloseRequest, AutoCloseTime)`
    CloseRequest,
    /// `CustomDoorManipulator.OnDeployed`'s, for its deployer (`io::door`)
    PairAttempt(Entity),
    /// `Lift`'s `Invoke(MoveDown, resetDelay)` (`base::lift`)
    LiftDown,
}

impl DoorTimer {
    /// `None`: a closure, which stays on ours' clock.
    pub fn method(self) -> Option<&'static str> {
        match self {
            Self::DelayedOpening => Some("Door.DelayedDoorOpening"),
            Self::CloseRequest => Some("Door.CloseRequest"),
            Self::PairAttempt(_) => None,
            Self::LiftDown => Some("Lift.MoveDown"),
        }
    }
}

/// `IsInvoking(DelayedDoorOpening)`
pub fn opening(world: &World, door: Entity) -> bool {
    invoke_lockstep::pending(world, door, Invoke::Door(DoorTimer::DelayedOpening))
}

/// Before [`super::door`]'s `RPC_OpenDoor`, which may refuse. Gotcha: a refused kick stays, so the next push is a kick.
/// port: GestureDoor.ServerKick
#[crate::probe::hit]
pub fn server_kick(world: &mut World, door: Entity) {
    if let Some(mut s) = world.get_mut::<DoorState>(door) {
        s.was_kick = true;
    }
}

/// port: GestureDoor.ShouldDelayOpen
/// port: Door.ShouldDelayOpen
#[crate::probe::hit]
pub fn should_delay_open(world: &World, player: Entity, door: Entity, d: &DoorFields) -> Option<f32> {
    let g = d.gesture.as_ref()?;
    let mut delay = if was_kick(world, door) { g.kick_delay } else { g.push_delay };
    if crate::entity::player_held::get_held_entity(world, player).is_some() {
        delay += g.weapon_delay;
    }
    (delay > 0.0).then_some(delay)
}

/// The leaves open now, or `delay` seconds on.
pub fn open_after(world: &mut World, door: Entity, delay: Option<f32>) {
    match delay {
        Some(delay) => invoke_lockstep::invoke(world, door, Invoke::Door(DoorTimer::DelayedOpening), delay),
        None => set_open(world, door, true),
    }
}

/// port: GestureDoor.OnPlayerOpenedDoor
/// port: DoorOneWayHandOpen.OnPlayerOpenedDoor
#[crate::probe::hit]
pub fn on_player_opened_door(world: &mut World, player: Entity, door: Entity, d: &DoorFields) {
    if let Some(after) = d.auto_close.filter(|&t| t > 0.0) {
        invoke_lockstep::invoke(world, door, Invoke::Door(DoorTimer::CloseRequest), after);
    }
    let Some(g) = &d.gesture else { return };
    let name = if was_kick(world, door) { &g.kick } else { &g.push };
    let scriptables = &world.resource::<crate::truth::Prefabs>().scriptables;
    let config = name.as_deref().and_then(|n| scriptables.get(n)).and_then(GestureConfig::parse);
    if let Some(config) = config {
        gesture::start(world, player, std::sync::Arc::new(config), Source::ServerAction, false);
    }
    if let Some(mut s) = world.get_mut::<DoorState>(door) {
        s.was_kick = false;
    }
}

/// port: Door.DelayedDoorOpening
/// port: Door.CloseRequest
#[crate::probe::hit]
pub fn run(world: &mut World, e: Entity, timer: DoorTimer) {
    match timer {
        DoorTimer::DelayedOpening => set_open(world, e, true),
        DoorTimer::CloseRequest => set_open(world, e, false),
        DoorTimer::PairAttempt(player) => crate::io::door::delayed_pair(world, e, player),
        DoorTimer::LiftDown => super::lift::move_down(world, e),
    }
}

/// `Door.CloseRequest` of an entity without door fields is `deployable::display`'s.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    let timer = [DoorTimer::DelayedOpening, DoorTimer::CloseRequest, DoorTimer::LiftDown].into_iter().find(|t| t.method() == Some(method));
    timer.filter(|t| *t != DoorTimer::CloseRequest || fields(world, e).is_some()).map(|t| run(world, e, t)).is_some()
}

fn set_open(world: &mut World, door: Entity, open: bool) {
    flags::set_local(world, door, OPEN, open);
    network::send_network_update_immediate(world, door);
}

fn was_kick(world: &World, door: Entity) -> bool {
    world.get::<DoorState>(door).is_some_and(|s| s.was_kick)
}

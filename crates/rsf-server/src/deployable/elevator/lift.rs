//! Moving the lift: `RequestMoveLiftTo` (Busy over the shaft, LeanTween `moveY`), `ClearBusy`,
//! and the lift's `Server_RaiseLowerFloor` RPC (direction flags for 0.7 s).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::{floor, floor_position, lift_of, owner_of};
use crate::base::flags::{BUSY, RESERVED1, RESERVED2, RESERVED6};
use crate::deployable::Timer as DTimer;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::Transform;
use crate::entity::invoke::Invoke;
use crate::entity::rpc_server::RpcError;

/// `GamePhysics.LineOfSight` mask of `RequestMoveLiftTo` (Construction).
const LOS_MASK: i32 = 2_097_152;
const BUTTON_PRESSED: &str = "assets/prefabs/deployable/elevator/effects/elevator-button-pressed.prefab";
/// `Invoke(ClearDirection, 0.7f)`.
const CLEAR_DIRECTION_DELAY: f32 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `Elevator.ClearBusy`
    ClearBusy,
    /// `ElevatorLift.ClearDirection`
    ClearDirection,
    /// `ElevatorStatic.ClearPowerOutput`
    ClearPowerOutput,
    /// `ElevatorStatic.UpdateFloorPositions`
    UpdateFloorPositions,
}

impl Timer {
    pub const ALL: [Self; 4] = [Self::ClearBusy, Self::ClearDirection, Self::ClearPowerOutput, Self::UpdateFloorPositions];

    pub fn method(self) -> &'static str {
        match self {
            Self::ClearBusy => "Elevator.ClearBusy",
            Self::ClearDirection => "ElevatorLift.ClearDirection",
            Self::ClearPowerOutput => "ElevatorStatic.ClearPowerOutput",
            Self::UpdateFloorPositions => "ElevatorStatic.UpdateFloorPositions",
        }
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::ClearBusy => clear_busy(world, e),
        Timer::ClearDirection => clear_direction(world, e),
        Timer::ClearPowerOutput => super::statics::clear_power_output(world, e),
        Timer::UpdateFloorPositions => super::statics::update_floor_positions(world, e),
    }
}

/// `Invoke(UpdateFloorPositions, 1f)`.
pub fn schedule_update_floor_positions(world: &mut World, e: Entity) {
    schedule(world, e, Timer::UpdateFloorPositions, 1.0);
}

/// `Invoke(t, delay)`: on lockstep's handler, else the sim clock (free-clock worlds have a handler too).
pub(super) fn schedule(world: &mut World, e: Entity, t: Timer, delay: f32) {
    if crate::determinism::lockstep_on(world) {
        ctx::invoke(world, e, DTimer::Elevator(t), delay);
    } else {
        crate::entity::invoke::schedule(world, e, Invoke::Deployable(DTimer::Elevator(t)), delay);
    }
}

/// `CancelInvoke(t)` on the clock [`schedule`] used.
pub(super) fn cancel(world: &mut World, e: Entity, t: Timer) {
    if crate::determinism::lockstep_on(world) {
        ctx::cancel(world, e, DTimer::Elevator(t));
    } else {
        crate::entity::invoke::cancel(world, e, Invoke::Deployable(DTimer::Elevator(t)));
    }
}

/// LeanTween `moveY` (linear, `Time.deltaTime`): `from` is read on the first step after `delay`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    to: f32,
    time: f32,
    delay: f32,
    passed: f32,
    from: Option<f32>,
}

fn pos(world: &World, e: Entity) -> rsf_physics::Vec3 {
    world.get::<Transform>(e).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into())
}

/// port: Elevator.LiftPositionToFloor — the floor whose position is nearest the lift.
#[crate::probe::hit]
pub fn lift_position_to_floor(world: &World, e: Entity) -> i32 {
    let Some(l) = lift_of(world, e) else { return 0 };
    let p = pos(world, l);
    let mut best = (-1, f32::MAX);
    for i in 0..=floor(world, e) {
        let d = crate::math::unity::distance_v(floor_position(world, e, i), p);
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

/// port: Elevator.Server_RaiseLowerElevator — `int.MinValue` bottom, `int.MaxValue` top, else
/// absolute or relative to the lift's floor; whether it wants up.
#[crate::probe::hit]
pub fn raise_lower(world: &mut World, e: Entity, target: i32, relative: bool) -> bool {
    let at = lift_position_to_floor(world, e);
    let target = match target {
        i32::MIN => 0,
        i32::MAX => floor(world, e),
        t if relative => at.wrapping_add(t),
        t => t,
    }
    .mono_clamp(0, floor(world, e));
    if !ctx::has(world, e, BUSY) {
        request_move_lift_to(world, e, target);
    }
    target > at
}

/// port: Elevator.RequestMoveLiftTo — powered, idle, a valid other floor, a lift with a clear
/// line to it: tween there at `LiftSpeedPerMetre`, Busy over the shaft until `+LiftEndMoveDelay`,
/// the crush trigger on while it goes below the top floor.
#[crate::probe::hit]
pub fn request_move_lift_to(world: &mut World, e: Entity, target: i32) -> Option<f32> {
    let p = crate::probe::call(world, "Elevator.RequestMoveLiftTo", |w| crate::probe::Site {
        ent: crate::probe::ent(w, e),
        user: None,
        v: vec![("targetFloor", target.into())],
    });
    let r = move_lift_to(world, e, target);
    crate::probe::ret(p, r.is_some());
    r
}

crate::probe::inventory::submit! { crate::probe::Port("Elevator.RequestMoveLiftTo") }

/// [`request_move_lift_to`] without its probe: the move's duration when it starts.
fn move_lift_to(world: &mut World, e: Entity, target: i32) -> Option<f32> {
    let is_static = super::static_load::is(world, e);
    if crate::plugins::device_hooks::elevator_move(world, e, target) || ctx::has(world, e, BUSY) || !(is_static || crate::emit::live::getters::io_is_powered(world, e)) || target < 0 || target > floor(world, e) {
        return None;
    }
    if lift_position_to_floor(world, e) == target {
        if is_static {
            super::statics::open_doors_at_floor(world, e, target);
        }
        return None;
    }
    let l = lift_of(world, e)?;
    if !super::triggers::can_move(world, l) {
        return None;
    }
    let to = floor_position(world, e, target);
    let from = pos(world, l);
    let phys = world.get_resource::<crate::physics::Physics>()?;
    if !phys.game().line_of_sight(from, to, LOS_MASK, 0.0, 0.0, None) {
        return None;
    }
    if is_static {
        super::statics::on_move_begin(world, e);
    }
    let speed = super::field_f32(world, e, "LiftSpeedPerMetre", 1.0);
    let delay = super::field_f32(world, e, "LiftMoveDelay", 0.0);
    let end_delay = super::field_f32(world, e, "LiftEndMoveDelay", 1.0);
    let travel = (from.y - to.y).abs() / speed;
    // init's `time <= 0 → Mathf.Epsilon`
    let tween_time = if travel <= 0.0 { f32::from_bits(1) } else { travel };
    world.entity_mut(l).insert(Tween { to: to.y, time: tween_time, delay, passed: 0.0, from: None });
    let time = travel + delay;
    ctx::set(world, e, BUSY, true);
    if target < floor(world, e) {
        super::triggers::toggle_hurt_trigger(world, l, true);
    }
    ctx::set(world, l, BUSY, true);
    schedule(world, e, Timer::ClearBusy, time + end_delay);
    for x in super::broadcast(world, e) {
        ctx::set(world, x, BUSY, true);
    }
    Some(time)
}

/// port: Elevator.ClearBusy
#[crate::probe::port(this = e)]
pub fn clear_busy(world: &mut World, e: Entity) {
    ctx::set(world, e, BUSY, false);
    if let Some(l) = lift_of(world, e) {
        super::triggers::toggle_hurt_trigger(world, l, false);
        ctx::set(world, l, BUSY, false);
    }
    for x in super::broadcast(world, e) {
        ctx::set(world, x, BUSY, false);
    }
    if super::static_load::is(world, e) {
        super::statics::clear_busy(world, e);
    }
}

/// port: ElevatorLift.ClearDirection
#[crate::probe::hit]
pub fn clear_direction(world: &mut World, l: Entity) {
    let f = ctx::flags(world, l);
    let new = f & !(RESERVED1 | RESERVED2 | RESERVED6);
    if new != f {
        crate::base::flags::set_local(world, l, RESERVED1 | RESERVED2 | RESERVED6, false);
        ctx::update(world, l);
    }
}

/// port: ElevatorLift.Hurt — `Some` for a lift: the hit goes to its owner floor (`None`: an
/// ownerless lift takes nothing).
#[crate::probe::hit]
pub fn hurt_owner(world: &World, e: Entity) -> Option<Option<Entity>> {
    world.get::<super::Lift>(e)?;
    Some(owner_of(world, e))
}

/// port: ElevatorLift.Server_RaiseLowerFloor (IsVisible 3 m: the surface guard)
#[crate::probe::hit]
pub fn rpc_raise_lower_floor(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let target = r.i32().or_kick(rpc)?;
    let relative = r.bool().or_kick(rpc)?;
    if crate::plugins::device_hooks::elevator_button(world, rpc.target, rpc.player, target, relative) {
        return Ok(());
    }
    let Some(owner) = owner_of(world, rpc.target) else { return Err(rpc.err()) };
    let up = raise_lower(world, owner, target, relative);
    let l = rpc.target;
    let old = ctx::flags(world, l);
    let mut new = old | if up { RESERVED1 } else { RESERVED2 };
    new = if target == i32::MIN || target == i32::MAX { new | RESERVED6 } else { new & !RESERVED6 };
    crate::base::flags::set_local(world, l, new & !old, true);
    crate::base::flags::set_local(world, l, old & !new, false);
    if new != old {
        ctx::update(world, l);
    }
    schedule(world, l, Timer::ClearDirection, CLEAR_DIRECTION_DELAY);
    let p = pos(world, l);
    crate::combat::effects::run_at(world, BUTTON_PRESSED, p, rsf_physics::v3(0.0, 1.0, 0.0), 0);
    Ok(())
}

/// LeanTween.update for the lifts' tweens (`LTDescr.updateInternal`, MOVE_Y).
pub fn frame(world: &mut World) {
    let dt = world.resource::<crate::sim::SimTime>().delta;
    let lifts: Vec<(Entity, Tween)> = crate::entity::net_cached::with_query::<(Entity, &Tween), (), _>(world, |q, w| q.iter(w).map(|(e, t)| (e, *t)).collect());
    for (l, mut t) in lifts {
        if t.delay > 0.0 {
            t.delay -= dt;
            world.entity_mut(l).insert(t);
            continue;
        }
        let from = *t.from.get_or_insert_with(|| pos(world, l).y);
        t.passed = (t.passed + dt).min(t.time);
        let ratio = t.passed / t.time;
        let y = from + (t.to - from) * ratio;
        if let Some(mut tf) = world.get_mut::<Transform>(l) {
            tf.position.y = y;
        }
        crate::entity::colliders::move_colliders(world, l);
        if let Some(mut tick) = world.get_mut::<crate::item_physics::net_position::PositionTick>(l) {
            tick.changed = true;
        }
        if t.passed >= t.time {
            world.entity_mut(l).remove::<Tween>();
        } else {
            world.entity_mut(l).insert(t);
        }
    }
}

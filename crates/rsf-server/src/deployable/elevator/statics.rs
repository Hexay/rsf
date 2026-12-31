//! ElevatorStatic (monument shafts): no entity links; the top floor (StaticTop, Reserved1) keeps
//! `floorPositions` (bottom first) and each lower floor its `ownerElevator`. A lift arriving at a
//! floor raises Reserved3 there (GetPassthroughAmount 1) for 10 s.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::{floor, lift_of, position};
use crate::base::flags::RESERVED3;
use crate::emit::live::getters::elevator_is_top;
use crate::deployable::ctx;

/// `Invoke(ClearPowerOutput, 10f)`.
const POWER_PULSE: f32 = 10.0;

/// The top floor's `floorPositions`, bottom first (index = that floor's `Floor`).
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct StaticFloors(pub Vec<Entity>);

/// A lower floor's `ownerElevator`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct StaticOwner(pub Entity);

/// port: ElevatorStatic.UpdateFloorPositions — the top floor's 200 m trace down: every other live
/// ElevatorStatic it hits, bottom first. Ours takes the ones straight below (same x/z) for the
/// hits on their trigger colliders.
#[crate::probe::hit]
pub fn update_floor_positions(world: &mut World, top: Entity) {
    if !elevator_is_top(world, top) {
        return;
    }
    let p = position(world, top);
    let mut below: Vec<(f32, Entity)> = world
        .query::<(Entity, &crate::entity::Transform)>()
        .iter(world)
        .filter(|&(e, _)| e != top && ctx::is(world, e, "ElevatorStatic"))
        .map(|(e, t)| (Vec3::from(t.position), e))
        .filter(|(q, _)| (q.x - p.x).abs() < 0.01 && (q.z - p.z).abs() < 0.01 && q.y < p.y && p.y - q.y <= 200.0)
        .map(|(q, e)| (q.y, e))
        .collect();
    below.sort_by(|a, b| a.0.total_cmp(&b.0));
    set_shaft(world, top, below.into_iter().map(|(_, e)| e).collect());
}

/// port: ElevatorStatic.SetFloorDetails (and the top's `Floor` = the count) over one shaft.
#[crate::probe::hit]
pub fn set_shaft(world: &mut World, top: Entity, floors: Vec<Entity>) {
    for (i, &e) in floors.iter().enumerate() {
        super::update_state(world, e, |s| s.floor = i as i32);
        world.entity_mut(e).insert(StaticOwner(top));
    }
    let n = floors.len() as i32;
    super::update_state(world, top, |s| s.floor = n);
    world.entity_mut(top).insert(StaticFloors(floors));
}

fn floors(world: &World, top: Entity) -> Vec<Entity> {
    world.get::<StaticFloors>(top).map(|f| f.0.clone()).unwrap_or_default()
}

/// port: ElevatorStatic.CallElevator — the owner (or a top floor itself) moves the lift here.
#[crate::probe::hit]
pub fn call_elevator(world: &mut World, e: Entity) {
    let to = floor(world, e);
    if let Some(owner) = world.get::<StaticOwner>(e).map(|o| o.0) {
        super::lift::request_move_lift_to(world, owner, to);
    } else if elevator_is_top(world, e) {
        super::lift::request_move_lift_to(world, e, to);
    }
}

/// port: ElevatorStatic.GetWorldSpaceFloorPosition — 1 m above the target floor's stand.
#[crate::probe::hit]
pub fn floor_position(world: &World, e: Entity, target: i32) -> Vec3 {
    let mut p = position(world, e);
    if target == floor(world, e) {
        return p + v3(0.0, 1.0, 0.0);
    }
    if let Some(&f) = usize::try_from(target).ok().and_then(|i| world.get::<StaticFloors>(e)?.0.get(i)) {
        p.y = position(world, f).y + 1.0;
    }
    p
}

/// `ElevatorAtFloor`.
fn at_floor(world: &World, top: Entity, f: i32) -> Option<Entity> {
    if f == floor(world, top) {
        return Some(top);
    }
    usize::try_from(f).ok().and_then(|i| floors(world, top).get(i).copied())
}

/// port: ElevatorStatic.OpenDoorsAtFloor — that floor's OpenLiftDoors.
#[crate::probe::hit]
pub fn open_doors_at_floor(world: &mut World, top: Entity, f: i32) {
    if let Some(x) = at_floor(world, top, f) {
        notify_lift_doors_open(world, x, true);
        on_lift_arrived_at_floor(world, x);
    }
}

/// port: ElevatorStatic.OnMoveBegin — the floor it leaves drops its power, the lift doors close.
#[crate::probe::hit]
pub fn on_move_begin(world: &mut World, top: Entity) {
    let f = super::lift::lift_position_to_floor(world, top);
    if let Some(x) = at_floor(world, top, f) {
        clear_power_output(world, x);
        super::lift::cancel(world, x, PULSE);
    }
    notify_lift_doors_open(world, top, false);
}

/// port: ElevatorStatic.ClearBusy (after Elevator.ClearBusy) — the floor it reached powers up,
/// the lift doors open.
#[crate::probe::hit]
pub fn clear_busy(world: &mut World, top: Entity) {
    let f = super::lift::lift_position_to_floor(world, top);
    if let Some(x) = at_floor(world, top, f) {
        on_lift_arrived_at_floor(world, x);
    }
    notify_lift_doors_open(world, top, true);
}

/// port: ElevatorLiftStatic.NotifyNewFloor — whether it can go up and down from there.
#[crate::probe::hit]
pub fn notify_new_floor(world: &mut World, lift: Entity, new: i32, total: i32) {
    if ctx::is(world, lift, "ElevatorLiftStatic") {
        ctx::set(world, lift, RESERVED3, new < total);
        ctx::set(world, lift, crate::base::flags::RESERVED4, new > 0);
    }
}

const PULSE: super::lift::Timer = super::lift::Timer::ClearPowerOutput;

/// port: ElevatorStatic.OnLiftArrivedAtFloor
#[crate::probe::hit]
pub fn on_lift_arrived_at_floor(world: &mut World, e: Entity) {
    set_power_output(world, e, true);
    super::lift::schedule(world, e, PULSE, POWER_PULSE);
}

/// port: ElevatorStatic.ClearPowerOutput
#[crate::probe::hit]
pub fn clear_power_output(world: &mut World, e: Entity) {
    set_power_output(world, e, false);
}

/// Reserved3, then `MarkDirty`.
fn set_power_output(world: &mut World, e: Entity, on: bool) {
    ctx::set(world, e, RESERVED3, on);
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::base::mark_dirty(io, id));
    }
}

/// port: Elevator.NotifyLiftEntityDoorsOpen — `SetOpen(state)` on the lift's Door children.
#[crate::probe::hit]
pub fn notify_lift_doors_open(world: &mut World, e: Entity, state: bool) {
    let Some(l) = lift_of(world, e) else { return };
    for c in crate::children::children_of(world, l) {
        crate::base::door_model::with_door(world, c, |env, d| rsf_deploy::doors::set_open(env, d, state, false));
    }
}

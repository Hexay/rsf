//! `CoalingTower`: which wagon stands under it, its three buttons and its saved fields; the emptying is `coaling_unload`.
//! TODO(exact): `WagonDetector` holds colliders (enter and leave order are PhysX's); ours asks what overlaps after each step.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::coaling_bounds::{cars_inside, flat, is_lined_up_to_unload, unloading_bounds, unloading_pos};
use super::train_sets;
use super::train_shunt::{Shunt, try_shunt_car_to};
use super::{coaling_unload as unload, wagon_loot};
use crate::base::flags::{BUSY, RESERVED1, RESERVED3, RESERVED4, RESERVED5, RESERVED8};
use crate::deployable::ctx::{self, Args, Rpc};
use crate::deployable::{Handler, Timer as Family};
use crate::entity::bounds::world_frame;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::Networkable;
use crate::math::unity as u;
use crate::truth::trains::TrainTracks;

pub const CLASS: &str = "CoalingTower";
pub const LINED_UP: i32 = RESERVED5;
const CHECK: &str = "CoalingTower.CheckWagonLinedUp";
/// `InvokeRandomized(CheckWagonLinedUp, 0.15, 0.15, 0.015)`
const CHECK_TIMING: (f32, f32) = (0.15, 0.015);

/// `ActionAttemptStatus`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    NoError,
    GenericError,
    NoTrainCar,
    NoNextTrainCar,
    NoPrevTrainCar,
    TrainIsMoving,
    OutputIsFull,
    AlreadyShunting,
    TrainHasThrottle,
}

impl Status {
    pub(super) const ALL: [Self; 9] = [
        Self::NoError,
        Self::GenericError,
        Self::NoTrainCar,
        Self::NoNextTrainCar,
        Self::NoPrevTrainCar,
        Self::TrainIsMoving,
        Self::OutputIsFull,
        Self::AlreadyShunting,
        Self::TrainHasThrottle,
    ];
}

/// What a tower keeps between calls.
#[derive(Debug, Clone, Default)]
pub struct Tower {
    /// Cars whose colliders are in `WagonDetector`.
    inside: Vec<Entity>,
    /// `activeTrainCarRef`; `activeUnloadableRef` is the same car if it is a `TrainCarUnloadable`.
    pub(super) active: Option<Entity>,
    /// `tcUnloadingNow`
    pub unloading: Option<Entity>,
    pub loot_type_index: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Check,
    BeginUnload,
    EmptyTenPercent,
}

impl Timer {
    pub const ALL: [Self; 3] = [Self::Check, Self::BeginUnload, Self::EmptyTenPercent];

    pub fn method(self) -> &'static str {
        match self {
            Self::Check => CHECK,
            Self::BeginUnload => "CoalingTower.WagonBeginUnloadAnim",
            Self::EmptyTenPercent => "CoalingTower.EmptyTenPercent",
        }
    }
}

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "CoalingTower.RPC_Unload" => rpc_unload,
        "CoalingTower.RPC_Next" => rpc_next,
        "CoalingTower.RPC_Prev" => rpc_prev,
        _ => return None,
    })
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::Check => {
            ctx::rearm_randomized(world, e, Family::CoalingTower(t), CHECK_TIMING.0, (CHECK, CHECK_TIMING.1));
            check_wagon_lined_up(world, e, true);
        }
        Timer::BeginUnload => unload::wagon_begin_unload_anim(world, e),
        Timer::EmptyTenPercent => {
            ctx::rearm(world, e, Family::CoalingTower(t), unload::REPEAT);
            unload::empty_ten_percent(world, e);
        }
    }
}

fn towers(world: &World) -> &[(Entity, Tower)] {
    world.get_resource::<TrainTracks>().map_or(&[], |t| &t.live.towers)
}

pub fn tower(world: &World, e: Entity) -> Option<&Tower> {
    towers(world).iter().find(|t| t.0 == e).map(|t| &t.1)
}

pub fn tower_mut(world: &mut World, e: Entity) -> Option<&mut Tower> {
    let live = &mut world.get_resource_mut::<TrainTracks>()?.into_inner().live;
    live.towers.iter_mut().find(|t| t.0 == e).map(|t| &mut t.1)
}

/// port: CoalingTower.InitShared — into `unloadersInWorld`; a saved one's `Load` and `PostServerLoad` with it.
#[crate::probe::hit]
pub fn init_shared(world: &mut World, e: Entity) {
    if !ctx::is(world, e, CLASS) || tower(world, e).is_some() {
        return;
    }
    let saved = world.get::<Restored>(e).map(|r| r.0.coaling_tower.as_deref().map_or(0, |t| t.loot_type_index));
    if saved.is_some() {
        for flag in [LINED_UP, RESERVED1, BUSY, RESERVED3, RESERVED4] {
            ctx::set_local(world, e, flag, false);
        }
    }
    if let Some(mut t) = world.get_resource_mut::<TrainTracks>() {
        t.live.towers.push((e, Tower { loot_type_index: saved.unwrap_or(0), ..Tower::default() }));
    }
}

/// port: CoalingTower.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if !ctx::is(world, e, CLASS) {
        return;
    }
    let Some(t) = tower(world, e) else { return };
    let id = |x: Option<Entity>| rsf_proto::generated::global::NetworkableId(x.map_or(0, |x| ctx::net_id(world, x)));
    msg.coaling_tower = Some(Box::new(rsf_proto::generated::protobuf::CoalingTower {
        loot_type_index: t.loot_type_index,
        ore_storage_id: id(unload::get_storage(world, e, true)),
        fuel_storage_id: id(unload::get_storage(world, e, false)),
        active_unloadable_id: id(t.active),
    }));
}

/// `WagonDetector` after a physics step.
pub fn trigger_step(world: &mut World) {
    let list: Vec<Entity> = towers(world).iter().map(|t| t.0).collect();
    for e in list {
        if world.get::<Networkable>(e).is_none() {
            if let Some(mut t) = world.get_resource_mut::<TrainTracks>() {
                t.live.towers.retain(|t| t.0 != e);
            }
            continue;
        }
        let now = cars_inside(world, e);
        let Some(t) = tower_mut(world, e) else { continue };
        let before = std::mem::replace(&mut t.inside, now.clone());
        for &c in before.iter().filter(|c| !now.contains(c)) {
            on_entity_leave(world, e, c);
        }
        for &c in now.iter().filter(|c| !before.contains(c)) {
            set_active_train_car(world, e, Some(c));
        }
    }
}

/// port: CoalingTower.OnEntityLeave
#[crate::probe::hit]
fn on_entity_leave(world: &mut World, e: Entity, ent: Entity) {
    if world.get::<Networkable>(ent).is_some() && tower(world, e).is_some_and(|t| t.active == Some(ent)) {
        set_active_train_car(world, e, None);
    }
}

/// port: CoalingTower.GetActiveTrainCar
#[crate::probe::hit]
pub fn get_active_train_car(world: &World, e: Entity) -> Option<Entity> {
    tower(world, e)?.active.filter(|&c| world.get::<Networkable>(c).is_some())
}

/// port: CoalingTower.GetActiveUnloadable
#[crate::probe::hit]
pub fn get_active_unloadable(world: &World, e: Entity) -> Option<Entity> {
    get_active_train_car(world, e).filter(|&c| ctx::is(world, c, wagon_loot::CLASS))
}

/// port: CoalingTower.SetActiveTrainCar
#[crate::probe::hit]
fn set_active_train_car(world: &mut World, e: Entity, train_car: Option<Entity>) {
    if get_active_train_car(world, e) == train_car {
        return;
    }
    if let Some(t) = tower_mut(world, e) {
        t.active = train_car;
    }
    check_wagon_lined_up(world, e, false);
    let timer = Family::CoalingTower(Timer::Check);
    if get_active_unloadable(world, e).is_some() {
        ctx::invoke_randomized(world, e, timer, CHECK_TIMING.0, CHECK_TIMING.0, CHECK_TIMING.1);
    } else {
        ctx::cancel(world, e, timer);
    }
    ctx::update(world, e);
}

/// port: CoalingTower.CheckWagonLinedUp(bool)
#[crate::probe::hit]
fn check_wagon_lined_up(world: &mut World, e: Entity, network_update: bool) {
    let under = get_active_unloadable(world, e).zip(unloading_bounds(world, e));
    let on = under.is_some_and(|(wagon, b)| is_lined_up_to_unload(world, wagon, b));
    if network_update {
        ctx::set(world, e, LINED_UP, on);
    } else {
        ctx::set_local(world, e, LINED_UP, on);
    }
}

/// port: CoalingTower.IsUnderAnUnloader — the first tower whose wagon it is: lined up, and `UnloadingPos`.
#[crate::probe::hit]
pub fn is_under_an_unloader(world: &World, train_car: Entity) -> Option<(bool, Vec3)> {
    let (e, _) = towers(world).iter().find(|t| get_active_unloadable(world, t.0) == Some(train_car))?;
    Some((ctx::has(world, *e, LINED_UP), unloading_pos(world, *e)))
}

fn action_failed(world: &mut World, rpc: &Rpc, status: Status) {
    ctx::rpc_player(world, rpc.target, rpc.player, "ActionFailed", Args(vec![status as u8, 1]));
}

/// port: CoalingTower.RPC_Unload — guard MaxDistance(3).
#[crate::probe::hit]
fn rpc_unload(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Err(status) = unload::try_unload_active_wagon(world, rpc.target) {
        action_failed(world, rpc, status);
    }
    Ok(())
}

/// port: CoalingTower.RPC_Next — guard MaxDistance(3).
#[crate::probe::hit]
fn rpc_next(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    match try_shunt_train(world, rpc.target, true) {
        Ok(()) => ctx::set(world, rpc.target, RESERVED3, true),
        Err(status) => action_failed(world, rpc, status),
    }
    Ok(())
}

/// port: CoalingTower.RPC_Prev — guard MaxDistance(3).
#[crate::probe::hit]
fn rpc_prev(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    match try_shunt_train(world, rpc.target, false) {
        Ok(()) => ctx::set(world, rpc.target, RESERVED4, true),
        Err(status) => action_failed(world, rpc, status),
    }
    Ok(())
}

/// port: CoalingTower.TryShuntTrain
#[crate::probe::hit]
pub(super) fn try_shunt_train(world: &mut World, e: Entity, next: bool) -> Result<(), Status> {
    if !ctx::has(world, e, RESERVED8) || ctx::has(world, e, RESERVED3) || ctx::has(world, e, RESERVED4) {
        return Err(Status::GenericError);
    }
    let active = get_active_train_car(world, e).ok_or(Status::NoTrainCar)?;
    let to = flat(unloading_pos(world, e));
    let forward = u::rotate(world_frame(world, e).1, v3(0.0, 0.0, 1.0));
    let ahead = u::dot_v(forward, to - world_frame(world, active).0) >= 0.0;
    let itself = ctx::is(world, active, wagon_loot::CLASS) && !ctx::has(world, e, LINED_UP) && ahead == next;
    let target = if itself { Some(active) } else { train_sets::try_get_adjacent_train_car(world, active, next, forward) };
    let target = target.ok_or(if next { Status::NoNextTrainCar } else { Status::NoPrevTrainCar })?;
    let direction = to - flat(world_frame(world, target).0);
    try_shunt_car_to(world, active, Shunt { direction, distance: direction.length(), target, tower: e, since: 0.0, from: Vec3::ZERO })
}

/// port: CoalingTower.ShuntEnded
#[crate::probe::hit]
pub fn shunt_ended(world: &mut World, e: Entity, status: Status) {
    if world.get::<Networkable>(e).is_none() {
        return;
    }
    let next = ctx::set_local(world, e, RESERVED3, false);
    if ctx::set_local(world, e, RESERVED4, false) || next {
        ctx::update(world, e);
    }
    if status != Status::NoError {
        ctx::rpc_group(world, e, "IssueDuringShunt", Args::new());
    }
}

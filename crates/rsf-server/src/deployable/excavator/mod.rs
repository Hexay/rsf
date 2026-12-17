//! The Giant Excavator: `DieselEngine` (diesel in slot 0 buys `runningTimePerFuelUnit` seconds;
//! on/off messages to everything within 20 m), `ExcavatorArm` (`arm.rs`) and its
//! `ExcavatorOutputPile`s. The signal computer's power flag is `events::excavator_signal`.
//! Docs: docs/server/EVENTS.md § Excavator.

pub mod arm;
pub mod scenario;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{DieselEngine as ProtoEngine, Entity as ProtoEntity, IOEntity};

use super::Handler;
use super::ctx::{self, ReadOr, Rpc};
use crate::base::flags::{ON, RESERVED3, RESERVED8};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::loot::LootInventory;
use crate::truth::excavator::ExcavatorArmFields;

/// `BroadcastEntityMessage`'s default radius and mask.
const MESSAGE_RADIUS: f32 = 20.0;
const MESSAGE_MASK: i32 = 1218652417;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "DieselEngine.EngineSwitch" => engine_switch,
        "ExcavatorArm.RPC_SetResourceTarget" => rpc_set_resource_target,
        "ExcavatorArm.RPC_StopMining" => |_, _| Ok(()),
        _ => return None,
    })
}

#[derive(Component, Debug, Clone, Default)]
pub struct Arm {
    pub moved_amount: f32,
    pub current_turn_throttle: f32,
    pub last_move_yaw: f32,
    pub excavator_start_time: f32,
    pub next_notification_time: f32,
    pub resource_mining_index: i32,
    /// `pendingResources`: None until `Init` (PostServerLoad / PostMapEntitySpawn; a spawned arm never has it).
    pub pending: Option<Vec<f32>>,
    pub output_piles: Vec<Entity>,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Engine {
    pub cached_fuel_time: f32,
    pub started_by_player: u64,
}

const TIMER: super::Timer = super::Timer::ExcavatorProduce;

pub fn arm_fields(world: &World, e: Entity) -> Option<ExcavatorArmFields> {
    ctx::prefab(world, e)?.fields.base.excavator_arm.clone()
}

fn running_time_per_fuel_unit(world: &World, e: Entity) -> Option<f32> {
    ctx::prefab(world, e)?.fields.base.diesel_engine
}

/// port: ExcavatorArm.Load (a restored record's state).
/// port: DieselEngine.Load
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let restored = world.get::<crate::entity::saved::Restored>(e).map(|r| (r.0.io_entity.as_deref().cloned(), r.0.diesel_engine.as_deref().cloned()));
    let (io, diesel) = restored.unwrap_or_default();
    if arm_fields(world, e).is_some() {
        let (moved_amount, resource_mining_index) = io.map_or((0.0, 0), |io| (io.generic_float1, io.generic_int1));
        world.entity_mut(e).insert(Arm { moved_amount, resource_mining_index, ..Default::default() });
    } else if running_time_per_fuel_unit(world, e).is_some() {
        let engine = match (io, diesel) {
            (Some(io), _) => Engine { cached_fuel_time: io.generic_float1, ..Default::default() },
            (None, Some(d)) => Engine { cached_fuel_time: d.fuel_time, started_by_player: d.started_by_player },
            _ => Engine::default(),
        };
        world.entity_mut(e).insert(engine);
    }
}

/// port: ExcavatorArm.PostServerLoad, in net id order. Not in a
/// replayed window (a live snapshot).
/// port: DieselEngine.PostServerLoad
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        // TODO(exact): a map arm here was Init'ed at vanilla's boot (pending amounts unsaved); ours leaves it un-Init'ed.
        return;
    }
    let mut es: Vec<(u64, Entity, bool)> = world
        .query::<(Entity, &crate::entity::Networkable, Option<&Arm>, Option<&Engine>)>()
        .iter(world)
        .filter(|(_, _, a, g)| a.is_some() || g.is_some())
        .map(|(e, n, a, _)| (n.id.0, e, a.is_some()))
        .collect();
    es.sort_unstable_by_key(|x| x.0);
    for (_, e, is_arm) in es {
        if is_arm {
            arm::init(world, e);
            if ctx::has(world, e, ON) && ctx::has(world, e, RESERVED8) {
                arm::begin_mining(world, e);
            } else {
                arm::stop_mining(world, e);
            }
        } else {
            let on = ctx::has(world, e, ON);
            broadcast(world, e, on);
        }
    }
}

/// Each fixed step: the engines' fuel burn and the arms' swing, in net id order.
pub fn fixed_update(world: &mut World) {
    let mut es: Vec<(u64, Entity, bool)> = crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable, Has<Arm>), Or<(With<Arm>, With<Engine>)>, _>(world, |q, w| {
        q.iter(w).map(|(e, n, arm)| (n.id.0, e, arm)).collect()
    });
    if es.is_empty() {
        return;
    }
    es.sort_unstable_by_key(|x| x.0);
    let dt = crate::clocks::fixed::FIXED_DT as f32;
    crate::clocks::fixed::each_step(world, |world, _| {
        for &(_, e, is_arm) in &es {
            if is_arm { arm::fixed_update(world, e, dt) } else { engine_fixed_update(world, e, dt) }
        }
    });
}

/// port: DieselEngine.FixedUpdate — while on: a unit of fuel when the cached time runs out, off at 0.
#[crate::probe::hit]
fn engine_fixed_update(world: &mut World, e: Entity, dt: f32) {
    if !ctx::has(world, e, ON) {
        return;
    }
    let Some(per_unit) = running_time_per_fuel_unit(world, e) else { return };
    let cached = world.get::<Engine>(e).map_or(0.0, |g| g.cached_fuel_time);
    let mut t = cached;
    if t <= dt && consume_fuel_item(world, e) {
        t = (f64::from(t) + f64::from(per_unit)) as f32;
    }
    t = (f64::from(t) - f64::from(dt)) as f32;
    let off = t <= 0.0;
    if off {
        t = 0.0;
    }
    if let Some(mut g) = world.get_mut::<Engine>(e) {
        g.cached_fuel_time = t;
    }
    if off {
        engine_off(world, e);
    }
}

/// port: DieselEngine.ConsumeFuelItem (1) — slot 0's item, then `UpdateHasFuelFlag`. The clan
/// score is not modelled.
#[crate::probe::hit]
fn consume_fuel_item(world: &mut World, e: Entity) -> bool {
    let Some(uid) = world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(0).map(|i| &inv.0.items[i])).filter(|it| it.amount >= 1).map(|it| it.uid) else {
        return false;
    };
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, 1);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return false };
    let Some(i) = inv.0.find(uid) else { return false };
    let gone = crate::item::take::use_item(&mut inv.0.items[i], n);
    inv.0.dirty = true;
    if gone {
        crate::item::removes::queue_loot(world, e, uid);
    }
    update_has_fuel_flag(world, e);
    true
}

/// port: DieselEngine.GetFuelAmount
#[crate::probe::hit]
fn fuel_amount(world: &World, e: Entity) -> i32 {
    world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(0).map(|i| inv.0.items[i].amount)).filter(|&a| a >= 1).unwrap_or(0)
}

/// port: DieselEngine.UpdateHasFuelFlag
#[crate::probe::hit]
fn update_has_fuel_flag(world: &mut World, e: Entity) {
    let fuel = fuel_amount(world, e) > 0;
    ctx::set(world, e, RESERVED3, fuel);
}

/// port: DieselEngine.PlayerStoppedLooting (before the base's close).
#[crate::probe::hit]
pub fn player_stopped_looting(world: &mut World, e: Entity, player: Entity) {
    if world.get::<Engine>(e).is_none() {
        return;
    }
    update_has_fuel_flag(world, e);
    let id = ctx::userid(world, player);
    if let Some(mut g) = world.get_mut::<Engine>(e) {
        g.started_by_player = id;
    }
}

/// port: DieselEngine.EngineSwitch (guard `IsVisible(6)`). Achievements are not modelled.
#[crate::probe::hit]
fn engine_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    let e = rpc.target;
    if !on {
        engine_off(world, e);
    } else if fuel_amount(world, e) > 0 {
        engine_on(world, e);
        let id = ctx::userid(world, rpc.player);
        if let Some(mut g) = world.get_mut::<Engine>(e) {
            g.started_by_player = id;
        }
    }
    Ok(())
}

/// port: DieselEngine.EngineOn
#[crate::probe::hit]
fn engine_on(world: &mut World, e: Entity) {
    ctx::set(world, e, ON, true);
    broadcast(world, e, true);
}

/// port: DieselEngine.EngineOff
#[crate::probe::hit]
fn engine_off(world: &mut World, e: Entity) {
    ctx::set(world, e, ON, false);
    broadcast(world, e, false);
}

/// port: BaseEntity.BroadcastEntityMessage(string,float,int) ("DieselEngineOn"/"DieselEngineOff") →the receivers'
/// `OnEntityMessage` (ExcavatorArm, ExcavatorSignalComputer).
#[crate::probe::hit]
fn broadcast(world: &mut World, from: Entity, on: bool) {
    let Some(at) = world.get::<crate::entity::Transform>(from).map(|t| t.position) else { return };
    for e in crate::weapons::explosive::radius::vis_entities(world, at.into(), MESSAGE_RADIUS, MESSAGE_MASK) {
        if world.get::<Arm>(e).is_some() {
            arm_on_entity_message(world, e, on);
        } else {
            crate::events::excavator_signal::on_engine_message(world, e, on);
        }
    }
}

/// port: ExcavatorArm.OnEntityMessage
#[crate::probe::hit]
fn arm_on_entity_message(world: &mut World, e: Entity, on: bool) {
    if on {
        ctx::set(world, e, RESERVED8, true);
    } else {
        ctx::set_local(world, e, RESERVED8, false);
        arm::stop_mining(world, e);
    }
}

/// port: ExcavatorArm.RPC_SetResourceTarget (guard `MaxDistance(3)`)
#[crate::probe::hit]
fn rpc_set_resource_target(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let target = rpc.read().string().or_kick(rpc)?;
    let e = rpc.target;
    let index = match target.as_str() {
        "HQM" => Some(0),
        "Sulfur" => Some(1),
        "Stone" => Some(2),
        "Metal" => Some(3),
        _ => None,
    };
    if let (Some(i), Some(mut a)) = (index, world.get_mut::<Arm>(e)) {
        a.resource_mining_index = i;
    }
    if !ctx::has(world, e, ON) {
        arm::begin_mining(world, e);
    }
    Ok(())
}

/// Ours' timers.
pub fn run_timer(world: &mut World, e: Entity) {
    arm::produce_timer(world, e);
}

/// port: ExcavatorArm.Save
/// port: DieselEngine.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(a) = world.get::<Arm>(e) {
        msg.io_entity = Some(Box::new(IOEntity { generic_float1: a.moved_amount, generic_int1: a.resource_mining_index, ..Default::default() }));
    }
    if let Some(g) = world.get::<Engine>(e) {
        let started_by_player = if info.for_disk { g.started_by_player } else { 0 };
        msg.diesel_engine = Some(Box::new(ProtoEngine { fuel_time: g.cached_fuel_time, started_by_player }));
    }
}

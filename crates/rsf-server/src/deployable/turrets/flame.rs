//! Flame turrets on `rsf_deploy::turrets::flame`: ServerInit's repeating `MovementUpdate` (0.1 s)
//! sweeps and queues the turret on `updateFlameTurretQueueServer`, which ServerMgr.Update drains
//! (`RunQueue`) before the AutoTurret and GunTrap queues.
//! TODO(exact): `OnAttacked`'s melee trigger and `OnDied`'s burst are not ported.

use bevy_ecs::prelude::*;
use rsf_deploy::turrets::CachedPrivilege;
use rsf_deploy::turrets::flame::{self, FlameDef, FlameTurret};

use super::{WorldEnv, contents::TargetContents};
use crate::deployable::{Timer, ctx};

pub const MOVEMENT_UPDATE: &str = "FlameTurret.MovementUpdate";

/// A flame turret's fields besides its prefab's and flags.
#[derive(Component, Debug, Clone, Copy)]
pub struct FlameState {
    pub turn_dir: i32,
    pub aim_dir: [f32; 3],
    pub last_movement_update: f32,
    pub next_fireball_time: f32,
    pub triggered_time: f32,
    pub last_server_think: f32,
    pub next_trigger_check_time: f32,
    pub privilege: CachedPrivilege,
    pub pending_fuel: f32,
}

impl Default for FlameState {
    fn default() -> Self {
        state(&FlameTurret::new(0, FlameDef::default()))
    }
}

fn state(t: &FlameTurret) -> FlameState {
    FlameState {
        turn_dir: t.turn_dir,
        aim_dir: t.aim_dir,
        last_movement_update: t.last_movement_update,
        next_fireball_time: t.next_fireball_time,
        triggered_time: t.triggered_time,
        last_server_think: t.last_server_think,
        next_trigger_check_time: t.next_trigger_check_time,
        privilege: t.privilege,
        pending_fuel: t.pending_fuel,
    }
}

pub(super) fn is_flame(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.fields.base.flame_turret.is_some())
}

fn def(world: &World, e: Entity) -> FlameDef {
    let Some(f) = ctx::prefab(world, e).and_then(|p| p.fields.base.flame_turret.clone()) else { return FlameDef::default() };
    FlameDef {
        arc: f.arc,
        triggered_duration: f.triggered_duration,
        flame_range: f.flame_range,
        flame_radius: f.flame_radius,
        fuel_per_sec: f.fuel_per_sec,
        damage_per_sec: f.damage_per_sec.iter().map(|&(t, a)| (t as i32, a)).collect(),
        triggered_effect: f.triggered_effect,
        fireball_prefab: f.fireball_prefab,
    }
}

fn model(world: &World, e: Entity) -> FlameTurret {
    let s = world.get::<FlameState>(e).copied().unwrap_or_default();
    let mut t = FlameTurret::new(ctx::net_id(world, e), def(world, e));
    t.flags = ctx::flags(world, e);
    t.turn_dir = s.turn_dir;
    t.aim_dir = s.aim_dir;
    t.last_movement_update = s.last_movement_update;
    t.next_fireball_time = s.next_fireball_time;
    t.triggered_time = s.triggered_time;
    t.last_server_think = s.last_server_think;
    t.next_trigger_check_time = s.next_trigger_check_time;
    t.privilege = s.privilege;
    t.pending_fuel = s.pending_fuel;
    t
}

fn store(world: &mut World, e: Entity, t: &FlameTurret) {
    if world.get_entity(e).is_ok() {
        world.entity_mut(e).insert(state(t));
    }
}

/// `FlameTurret.ServerInit` (the base chain is lifecycle's).
pub fn server_init(world: &mut World, e: Entity) {
    if !is_flame(world, e) {
        return;
    }
    world.entity_mut(e).insert((TargetContents::default(), FlameState::default()));
    let t = model(world, e);
    flame::server_init(&mut WorldEnv(world), &t);
}

/// `InvokeRepeating(MovementUpdate, delay, repeat)`
pub(super) fn invoke_movement(world: &mut World, e: Entity, delay: f32, repeat: f32) {
    ctx::invoke_repeating(world, e, Timer::FlameMovement, delay, repeat);
}

/// The `MovementUpdate` invoke's run.
pub fn run_movement(world: &mut World, e: Entity) {
    if world.get::<FlameState>(e).is_none() {
        return;
    }
    ctx::rearm(world, e, Timer::FlameMovement, 0.1);
    let mut t = model(world, e);
    flame::movement_update(&mut WorldEnv(world), &mut t);
    store(world, e, &t);
}

/// `FlameTurret.updateFlameTurretQueueServer.RunQueue(0.25)`.
/// TODO(exact): the whole queue each frame; vanilla stops on a wall-clock budget.
pub fn run_queue(world: &mut World) {
    let ids = super::queued(world, |q| &q.flame_turrets);
    if ids.is_empty() {
        return;
    }
    if let Some(mut q) = world.get_resource_mut::<super::Queues>() {
        q.flame_turrets.clear();
    }
    for id in ids {
        let Some(e) = crate::farming::entity_of(world, id) else { continue };
        let mut t = model(world, e);
        flame::run_job(&mut WorldEnv(world), &mut t);
        store(world, e, &t);
    }
}

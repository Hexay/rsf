//! Gun traps on `rsf_deploy::turrets::gun_trap`: ServerInit / DoServerDestroy keep
//! `GunTrap.updateGunTrapWorkQueue`, which ServerMgr.Update runs after the AutoTurret tick queue.
//! Flame turrets: [`flame`]. Both triggers' contents: [`contents::step`].

mod contents;
mod env;
pub mod flame;
mod flame_env;

use bevy_ecs::prelude::*;
use rsf_deploy::turrets::CachedPrivilege;
use rsf_deploy::turrets::gun_trap::{self, GunTrap, GunTrapDef};

use crate::deployable::ctx;
pub use contents::trigger_contents;
pub use env::WorldEnv;

/// `triggeredTime`, `triggerCooldown`, `_cachedPriv` / `_cacheTimeout`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct GunTrapState {
    pub triggered_time: f32,
    pub trigger_cooldown: f32,
    pub privilege: CachedPrivilege,
}

type Queues = crate::autoturret::schedule::Queues;

/// A ListHashSet `Add`: appended once.
fn queue_add(world: &mut World, list: fn(&mut Queues) -> &mut Vec<u64>, id: u64) {
    let mut q = world.get_resource_or_init::<Queues>();
    let l = list(&mut q);
    if !l.contains(&id) {
        l.push(id);
    }
}

/// A ListHashSet `Remove`: the last takes its slot.
fn queue_remove(world: &mut World, list: fn(&mut Queues) -> &mut Vec<u64>, id: u64) {
    if let Some(mut q) = world.get_resource_mut::<Queues>() {
        let l = list(&mut q);
        if let Some(i) = l.iter().position(|&t| t == id) {
            l.swap_remove(i);
        }
    }
}

fn queued(world: &World, list: fn(&Queues) -> &Vec<u64>) -> Vec<u64> {
    world.get_resource::<Queues>().map_or_else(Vec::new, |q| list(q).clone())
}

pub use contents::step as trigger_step;

fn is_gun_trap(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.fields.base.gun_trap.is_some())
}

fn def(world: &World, e: Entity) -> GunTrapDef {
    let Some(f) = ctx::prefab(world, e).and_then(|p| p.fields.base.gun_trap.clone()) else { return GunTrapDef::default() };
    let ammo_type = world.resource::<crate::truth::ItemDefinitions>().by_name(&f.ammo).map_or(0, |d| d.itemid);
    GunTrapDef { num_pellets: f.num_pellets, aim_cone: f.aim_cone, ammo_type, gun_fire_effect: f.gun_fire_effect, muzzle_bone: ctx::pooled(world, "muzzle") }
}

/// `e`'s gun trap now.
fn model(world: &World, e: Entity) -> GunTrap {
    let s = world.get::<GunTrapState>(e).copied().unwrap_or_default();
    GunTrap {
        id: ctx::net_id(world, e),
        def: def(world, e),
        flags: ctx::flags(world, e),
        triggered_time: s.triggered_time,
        trigger_cooldown: s.trigger_cooldown,
        privilege: s.privilege,
    }
}

fn store(world: &mut World, e: Entity, t: &GunTrap) {
    if world.get_entity(e).is_err() {
        return;
    }
    let s = GunTrapState { triggered_time: t.triggered_time, trigger_cooldown: t.trigger_cooldown, privilege: t.privilege };
    world.entity_mut(e).insert(s);
}

/// `GunTrap.ServerInit` (the base chain is lifecycle's).
pub fn server_init(world: &mut World, e: Entity) {
    if !is_gun_trap(world, e) {
        flame::server_init(world, e);
        return;
    }
    world.entity_mut(e).insert(contents::TargetContents::default());
    let t = model(world, e);
    gun_trap::server_init(&mut WorldEnv(world), &t);
}

/// `GunTrap.DoServerDestroy` (the base chain is kill's).
pub fn on_kill(world: &mut World, e: Entity) {
    if !is_gun_trap(world, e) {
        return;
    }
    let t = model(world, e);
    gun_trap::do_server_destroy(&mut WorldEnv(world), &t);
}

/// `GunTrap.updateGunTrapWorkQueue.RunList(gun_trap_budget_ms)`.
/// TODO(exact): every job each frame; vanilla stops on a wall-clock budget and resumes there.
pub fn run_queue(world: &mut World) {
    for id in queued(world, |q| &q.gun_traps) {
        let Some(e) = crate::farming::entity_of(world, id) else { continue };
        let mut t = model(world, e);
        gun_trap::run_job(&mut WorldEnv(world), &mut t);
        store(world, e, &t);
    }
}

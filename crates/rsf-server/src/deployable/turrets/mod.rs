//! Gun traps on `rsf_deploy::turrets::gun_trap`: ServerInit / DoServerDestroy keep
//! `GunTrap.updateGunTrapWorkQueue`, which ServerMgr.Update runs after the AutoTurret tick queue.

mod contents;
mod env;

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

/// `GunTrap.updateGunTrapWorkQueue` (a ListHashSet: insertion order, swap-remove).
#[derive(Resource, Debug, Default)]
pub struct GunTrapQueue(pub Vec<u64>);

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
        return;
    }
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
    let Some(ids) = world.get_resource::<GunTrapQueue>().map(|q| q.0.clone()) else { return };
    for id in ids {
        let Some(e) = crate::farming::entity_of(world, id) else { continue };
        let mut t = model(world, e);
        gun_trap::run_job(&mut WorldEnv(world), &mut t);
        store(world, e, &t);
    }
}

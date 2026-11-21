//! The SAM's invokes: ServerInit's TargetScan, TargetScan's WeaponTick (lockstep: the shared
//! `InvokeHandler`; else ours' own dues, as `autoturret::schedule`). Replays: none.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::{Sam, scan, time, weapon};
use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, invoke_randomized};

pub const TARGET_SCAN: &str = "SamSite.TargetScan";
pub const WEAPON_TICK: &str = "SamSite.WeaponTick";
pub const SELF_HEAL: &str = "SamSite.SelfHeal";

/// (repeat, random) of each invoke.
const SCAN: (f32, f32) = (3.0, 0.2);
const WEAPON: (f32, f32) = (0.5, 0.2);

/// Without lockstep: each SAM's next TargetScan / WeaponTick.
#[derive(Resource, Debug, Default)]
pub struct Dues {
    scan: HashMap<Entity, f64>,
    weapon: HashMap<Entity, f64>,
    heal: HashMap<Entity, f64>,
}

fn replaying(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.clocks.recorded)
}

fn lockstep(world: &World) -> bool {
    world.contains_resource::<InvokeHandler>()
}

/// `InvokeRandomized(TargetScan, 1, 3, 0.2)`; a restored SAM's is lockstep's boot list.
pub(super) fn server_init(world: &mut World, e: Entity) {
    if world.get_resource::<crate::stability::LoadingSave>().is_some() || replaying(world) {
        return;
    }
    if lockstep(world) {
        return invoke_randomized(world, e, TARGET_SCAN, 1.0, SCAN.0, SCAN.1);
    }
    let at = f64::from(time(world)) + 1.0;
    world.get_resource_or_init::<Dues>().scan.insert(e, at);
}

pub(super) fn forget(world: &mut World, e: Entity) {
    if let Some(mut d) = world.get_resource_mut::<Dues>() {
        d.scan.remove(&e);
        d.weapon.remove(&e);
        d.heal.remove(&e);
    }
}

/// `Invoke(SelfHeal, delay)` (a pending one replaced).
pub(super) fn invoke_self_heal(world: &mut World, e: Entity, delay: f32) {
    if replaying(world) {
        return;
    }
    if lockstep(world) {
        return invoke_randomized(world, e, SELF_HEAL, delay, -1.0, 0.0);
    }
    let at = f64::from(time(world)) + f64::from(delay);
    world.get_resource_or_init::<Dues>().heal.insert(e, at);
}

/// `InvokeRandomized(WeaponTickCB, 0, 0.5, 0.2)` (re-queued every scan that holds a target).
pub(super) fn invoke_weapon_tick(world: &mut World, e: Entity) {
    if replaying(world) {
        return;
    }
    if lockstep(world) {
        return invoke_randomized(world, e, WEAPON_TICK, 0.0, WEAPON.0, WEAPON.1);
    }
    let at = f64::from(time(world));
    world.get_resource_or_init::<Dues>().weapon.insert(e, at);
}

/// `CancelInvoke(WeaponTickCB)`.
pub(super) fn cancel_weapon_tick(world: &mut World, e: Entity) {
    if lockstep(world) {
        return cancel_invoke(world, e, WEAPON_TICK);
    }
    if let Some(mut d) = world.get_resource_mut::<Dues>() {
        d.weapon.remove(&e);
    }
}

/// An `InvokeHandler` action of a SAM; `false`: not one of these.
pub fn run_invoke(world: &mut World, e: Entity, method: &str) -> bool {
    if world.get::<Sam>(e).is_none() {
        return false;
    }
    match method {
        TARGET_SCAN => scan::target_scan(world, e),
        WEAPON_TICK => weapon::weapon_tick(world, e),
        SELF_HEAL => super::heal::self_heal(world, e),
        _ => return false,
    }
    true
}

/// Without lockstep: every due invoke in entity order, its repeat and jitter set before it runs.
pub fn update(world: &mut World) {
    if lockstep(world) || !world.contains_resource::<Dues>() {
        return;
    }
    let now = f64::from(time(world));
    for (method, (repeat, random)) in [(TARGET_SCAN, SCAN), (WEAPON_TICK, WEAPON)] {
        let d = world.resource::<Dues>();
        let list = if method == TARGET_SCAN { &d.scan } else { &d.weapon };
        let mut due: Vec<Entity> = list.iter().filter(|&(_, &t)| t <= now).map(|(&e, _)| e).collect();
        due.sort_unstable();
        for e in due {
            let jitter = crate::rand::unpinned_range(world, method, -random, random);
            let next = now + f64::from(repeat + jitter);
            let mut d = world.resource_mut::<Dues>();
            let list = if method == TARGET_SCAN { &mut d.scan } else { &mut d.weapon };
            if let Some(t) = list.get_mut(&e) {
                *t = next;
            }
            run_invoke(world, e, method);
        }
    }
    let mut heal: Vec<Entity> = world.resource::<Dues>().heal.iter().filter(|&(_, &t)| t <= now).map(|(&e, _)| e).collect();
    heal.sort_unstable();
    for e in heal {
        world.resource_mut::<Dues>().heal.remove(&e);
        run_invoke(world, e, SELF_HEAL);
    }
}

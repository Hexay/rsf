//! The SAM's invokes: ServerInit's TargetScan, TargetScan's WeaponTick (lockstep: the shared
//! `InvokeHandler`; else ours' own dues, as `autoturret::schedule`). A window replay's restored
//! SAM takes its first scan from the `sam` clock pins ([`seed_restored`]); repeats are ours' draws.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::{Sam, scan, time, weapon};
use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, invoke_randomized};
use crate::entity::invoke_lockstep::on_handler;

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

/// Once, on a window replay's first frame: each SAM the start save restored gets TargetScan's
/// first due, vanilla's first run after the save from the `sam` pins (the save holds no invoke
/// queue); without a row (a tap before SamClockTap) ours' own, a second on. A SAM spawned in the
/// window is `server_init`'s: InvokeRandomized's initial 1 s is exact.
fn seed_restored(world: &mut World) {
    let Some(mut pins) = world.get_resource_mut::<crate::gather::pins::SpawnPins>() else { return };
    if !pins.clocks.recorded || pins.clocks.sam_seeded {
        return;
    }
    pins.clocks.sam_seeded = true;
    let rows = std::mem::take(&mut pins.clocks.sam);
    let loaded = world.get_resource::<crate::persist::clocks::LoadedAt>().map_or(f32::NEG_INFINITY, |l| l.time);
    let now = f64::from(time(world));
    let sams: Vec<(Entity, u64)> =
        crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable), With<Sam>, _>(world, |q, w| q.iter(w).map(|(e, n)| (e, n.id.0)).collect());
    if sams.is_empty() {
        return;
    }
    let mut d = world.get_resource_or_init::<Dues>();
    for (e, id) in sams {
        let first = rows.get(&id.to_string()).and_then(|q| q.iter().filter_map(|t| t.tt.map(f32::from_bits)).find(|&at| at > loaded));
        d.scan.entry(e).or_insert_with(|| first.map_or(now + 1.0, f64::from));
    }
}

fn lockstep(world: &World) -> bool {
    world.contains_resource::<InvokeHandler>()
}

/// `InvokeRandomized(TargetScan, 1, 3, 0.2)`; a window replay's restored SAM: [`seed_restored`].
pub(super) fn server_init(world: &mut World, e: Entity) {
    if on_handler(world) {
        return invoke_randomized(world, e, TARGET_SCAN, 1.0, SCAN.0, SCAN.1);
    }
    if world.get_resource::<crate::stability::LoadingSave>().is_some() {
        return;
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
    if on_handler(world) {
        return invoke_randomized(world, e, SELF_HEAL, delay, -1.0, 0.0);
    }
    let at = f64::from(time(world)) + f64::from(delay);
    world.get_resource_or_init::<Dues>().heal.insert(e, at);
}

/// `InvokeRandomized(WeaponTickCB, 0, 0.5, 0.2)` (re-queued every scan that holds a target).
pub(super) fn invoke_weapon_tick(world: &mut World, e: Entity) {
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
    let run: fn(&mut World, Entity) = match method {
        TARGET_SCAN => scan::target_scan,
        WEAPON_TICK => weapon::weapon_tick,
        SELF_HEAL => super::heal::self_heal,
        _ => return false,
    };
    if world.get::<Sam>(e).is_some() {
        run(world, e);
    }
    true
}

/// Without lockstep: every due invoke in entity order, its repeat and jitter set before it runs.
pub fn update(world: &mut World) {
    if lockstep(world) {
        return;
    }
    seed_restored(world);
    if !world.contains_resource::<Dues>() {
        return;
    }
    let now = f64::from(time(world));
    for (method, (repeat, random)) in [(TARGET_SCAN, SCAN), (WEAPON_TICK, WEAPON)] {
        let d = world.resource::<Dues>();
        let list = if method == TARGET_SCAN { &d.scan } else { &d.weapon };
        let mut due: Vec<Entity> = list.iter().filter(|&(_, &t)| t <= now).map(|(&e, _)| e).collect();
        due.sort_unstable();
        for e in due {
            // vanilla's DoTick draw on a window replay (tools/tap JitterTap), else ours
            let id = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
            let jitter = id
                .and_then(|id| crate::rand::jitter::pinned(world, method, id, random))
                .unwrap_or_else(|| crate::rand::unpinned_range(world, method, -random, random));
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

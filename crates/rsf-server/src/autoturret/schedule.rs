//! The turret's schedule: `ServerInit`'s three invokes (lockstep: on the shared `InvokeHandler`;
//! else ours' own dues), and `ServerMgr.Update`'s three work queues (scan list, ammo, tick), each
//! drained whole as under tools/tap RSF_DETERMINISM.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use rsf_deploy::turrets::auto::{action_send_aim_dir, action_server_do, action_server_think};

use super::{Brain, aim, realtime, replaying, scan, time, weapon, with_brain};
use crate::deployable::ctx;
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};

pub use rsf_deploy::turrets::auto::{SEND_AIM_DIR, SERVER_DO, SERVER_THINK};
pub const UPDATE_ATTACHED_WEAPON: &str = "AutoTurret.UpdateAttachedWeapon";

/// (repeat, random) of `ServerInit`'s invokes, in its order: [`METHODS`].
const TIMING: [(f32, f32); 3] = [(0.2, 0.0), (0.03, 0.05), (0.2, 0.05)];
const METHODS: [&str; 3] = [SERVER_THINK, SERVER_DO, SEND_AIM_DIR];

/// `updateAutoTurretScanQueue` (persistent), `updateAutoTurretAmmoQueue`, `updateTurretTick`;
/// without lockstep, each turret's own invoke dues.
#[derive(Resource, Debug, Default)]
pub struct Queues {
    scan: Vec<Entity>,
    ammo: VecDeque<Entity>,
    tick: VecDeque<Entity>,
    own: HashMap<Entity, [f64; 3]>,
    /// In scheduling order, in which `InvokeHandlerBase.DoTick` runs what is due.
    weapon_due: Vec<(Entity, f64)>,
    /// `GunTrap.updateGunTrapWorkQueue` (a ListHashSet: insertion order, swap-remove), net ids.
    pub(crate) gun_traps: Vec<u64>,
    /// `FlameTurret.updateFlameTurretQueueServer`, as `gun_traps`.
    pub(crate) flame_turrets: Vec<u64>,
}

impl Queues {
    pub(super) fn forget(&mut self, e: Entity) {
        self.scan.retain(|&x| x != e);
        self.own.remove(&e);
        self.weapon_due.retain(|w| w.0 != e);
    }
}

fn push(q: &mut VecDeque<Entity>, e: Entity) {
    if !q.contains(&e) {
        q.push_back(e);
    }
}

/// `updateTurretTick` / `updateAutoTurretAmmoQueue`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkQueue {
    Tick,
    Ammo,
}

/// `ObjectWorkQueue<AutoTurret>.Add` past `ShouldAdd`: queued once.
pub fn enqueue(world: &mut World, q: WorkQueue, e: Entity) {
    let mut qs = world.get_resource_or_init::<Queues>();
    push(if q == WorkQueue::Tick { &mut qs.tick } else { &mut qs.ammo }, e);
}

/// The scan list (`updateAutoTurretScanQueue`), in insertion order.
pub(super) fn scan_list(world: &World) -> Vec<Entity> {
    world.get_resource::<Queues>().map_or_else(Vec::new, |q| q.scan.clone())
}

/// port: AutoTurret.ServerInit — the scheduling half (power and interference: `io::spawn`); the
/// loaded `aimDir` (`Load`). A restored turret's invokes are lockstep's boot list, else its own
/// dues (a replay of a capture without ClockTap's turret ticks: hackcrate-hackprogress' sentry). Replays: no
/// invokes but the `ServerThink`/`ServerDo` timers (`autoturret::replay`), and the sentries are `clocks::sentry`'s.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(p) = ctx::prefab(world, e) else { return };
    let player = !p.is("NPCAutoTurret");
    if !p.is("AutoTurret") || (replaying(world) && !player) {
        crate::clocks::sentry::spawned(world, e);
        return;
    }
    let restored = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.autoturret.as_deref()).map(|a| rsf_physics::v3(a.aim_dir.x, a.aim_dir.y, a.aim_dir.z));
    world.entity_mut(e).insert(Brain::new(player, restored.unwrap_or(rsf_physics::Vec3::ZERO)));
    if let Some(mut c) = world.get_mut::<crate::loot::LootInventory>(e).filter(|_| player) {
        c.0.accept = crate::item::container::Accept::Turret { ammo_types: 0 };
    }
    let mut q = world.get_resource_or_init::<Queues>();
    if !q.scan.contains(&e) {
        q.scan.push(e);
    }
    let lockstep = world.contains_resource::<InvokeHandler>();
    let restored = world.get_resource::<crate::stability::LoadingSave>().is_some();
    if replaying(world) {
        super::replay::arm_timers(world, e, restored);
        return;
    }
    if restored && lockstep {
        return;
    }
    let mut dues = [0.0; 3];
    let actions = [action_server_think(), action_server_do(), action_send_aim_dir()];
    for (i, (method, (repeat, random))) in actions.into_iter().zip(TIMING).enumerate() {
        // TODO(exact): heuristic phase; vanilla drew a restored turret's at its boot, before the save.
        // Own stream: sharing the site's shifts an in-window turret's draws (vehicles-ramupdate).
        // det boots like vanilla, so its restored turrets draw at their boot ServerInit (pinned)
        let initial = if restored && !crate::determinism::det(world) {
            crate::rand::unpinned_range(world, "AutoTurret.ServerInit.restored", 0.0, 1.0)
        } else {
            crate::rand::range(world, "AutoTurret.ServerInit", 0.0, 1.0)
        };
        if lockstep {
            invoke_randomized(world, e, method, initial, repeat, random);
        }
        dues[i] = f64::from(time(world) + initial);
    }
    if !lockstep {
        world.resource_mut::<Queues>().own.insert(e, dues);
    }
}

/// `Invoke(actionUpdateAttachedWeapon, 0.5)`.
pub(super) fn invoke_update_attached_weapon(world: &mut World, e: Entity) {
    if world.contains_resource::<InvokeHandler>() {
        invoke_randomized(world, e, UPDATE_ATTACHED_WEAPON, 0.5, -1.0, 0.0);
    } else {
        let at = f64::from(time(world)) + 0.5;
        let mut q = world.get_resource_or_init::<Queues>();
        // scheduled again while pending, it goes last
        q.weapon_due.retain(|w| w.0 != e);
        q.weapon_due.push((e, at));
    }
}

/// `IsInvoking(actionUpdateAttachedWeapon)`.
pub(super) fn update_attached_weapon_pending(world: &World, e: Entity) -> bool {
    match world.get_resource::<InvokeHandler>() {
        Some(h) => h.is_invoking(e, UPDATE_ATTACHED_WEAPON),
        None => world.get_resource::<Queues>().is_some_and(|q| q.weapon_due.iter().any(|w| w.0 == e)),
    }
}

/// An `InvokeHandler` action of a turret; `false`: not one of these.
pub fn run_invoke(world: &mut World, e: Entity, method: &str) -> bool {
    let run: fn(&mut World, Entity) = match method {
        SERVER_THINK => server_think,
        SERVER_DO => server_do,
        SEND_AIM_DIR => send_aim_dir,
        UPDATE_ATTACHED_WEAPON => weapon::update_attached_weapon,
        _ => return false,
    };
    if world.get::<Brain>(e).is_some() {
        run(world, e);
    }
    true
}

/// port: AutoTurret.ServerThink
#[crate::probe::hit]
fn server_think(world: &mut World, e: Entity) {
    let now = f64::from(time(world));
    let ammo = with_brain(world, e, |_, b| {
        let due = b.weapon.total_ammo_dirty && now > b.weapon.next_ammo_check;
        if due {
            b.weapon.total_ammo_dirty = false;
            b.weapon.next_ammo_check = now + 0.5;
        }
        due
    });
    enqueue(world, WorkQueue::Tick, e);
    if ammo == Some(true) {
        enqueue(world, WorkQueue::Ammo, e);
    }
}

/// port: AutoTurret.ServerDo
#[crate::probe::hit]
fn server_do(world: &mut World, e: Entity) {
    let rt = realtime(world);
    with_brain(world, e, |w, b| {
        let dt = (rt - b.last_server_tick) as f32;
        b.last_server_tick = rt;
        aim::update_facing_to_target(w, e, b, dt);
    });
}

/// port: AutoTurret.SendAimDir
#[crate::probe::hit]
fn send_aim_dir(world: &mut World, e: Entity) {
    with_brain(world, e, |w, b| {
        let targeting = scan::has_target(w, b);
        crate::clocks::send_aim_dir(w, e, b.aim_dir, &mut b.last_sent, targeting);
    });
}

/// port: AutoTurret.RunScheduledTick
#[crate::probe::hit]
pub(crate) fn run_scheduled_tick(world: &mut World, e: Entity) {
    let now = time(world);
    with_brain(world, e, |w, b| {
        if b.last_tick_time == 0.0 {
            b.last_tick_time = now;
        }
        if !scan::is_online(w, e) {
            aim::offline_tick(b);
        } else if !super::is_being_controlled(b) {
            if scan::has_target(w, b) {
                super::tick::target_tick(w, e, b);
            } else {
                aim::idle_tick(w, e, b, now - b.last_tick_time);
            }
        }
        b.last_tick_time = now;
    });
}

/// port: AutoTurret.UpdateAutoTurretScanQueue.RunJob (`ShouldAdd`: `IsValid`)
#[crate::probe::hit]
fn scan_job(world: &mut World, entity: Entity) {
    if crate::entity::is_valid(world, Some(entity)) {
        target_scan(world, entity);
    }
}

/// `AutoTurret.TargetScan` over the turret's `Brain`.
pub(crate) fn target_scan(world: &mut World, e: Entity) {
    with_brain(world, e, |w, b| scan::target_scan(w, e, b));
}

/// port: AutoTurret.UpdateAutoTurretAmmoQueue.RunJob (`ShouldAdd`: `IsValid`)
#[crate::probe::hit]
fn ammo_job(world: &mut World, entity: Entity) {
    if crate::entity::is_valid(world, Some(entity)) {
        weapon::update_total_ammo(world, entity);
    }
}

/// port: AutoTurret.UpdateAutoTurretTick.RunJob (`ShouldAdd`: `IsValid`)
#[crate::probe::hit]
fn tick_job(world: &mut World, entity: Entity) {
    if crate::entity::is_valid(world, Some(entity)) {
        run_scheduled_tick(world, entity);
    }
}

/// `ServerMgr.Update`'s turret queues: every scan, the ammo jobs, the scheduled ticks.
pub fn update(world: &mut World) {
    let Some(mut q) = world.get_resource_mut::<Queues>() else { return };
    let scans = q.scan.clone();
    let ammo: Vec<Entity> = q.ammo.drain(..).collect();
    let ticks: Vec<Entity> = q.tick.drain(..).collect();
    for &e in &scans {
        if world.get::<Brain>(e).is_some_and(|b| b.player) {
            weapon::watch(world, e);
        }
    }
    for e in scans {
        scan_job(world, e);
    }
    for e in ammo {
        ammo_job(world, e);
    }
    for e in ticks {
        tick_job(world, e);
    }
}

/// Ours' schedule without lockstep: each due invoke, its repeat and jitter after it.
pub fn run_own_invokes(world: &mut World) {
    if world.contains_resource::<InvokeHandler>() || !world.contains_resource::<Queues>() {
        return;
    }
    let now = f64::from(time(world));
    let mut q = world.resource_mut::<Queues>();
    let weapons: Vec<Entity> = q.weapon_due.iter().filter(|w| w.1 <= now).map(|w| w.0).collect();
    q.weapon_due.retain(|w| w.1 > now);
    let mut own: Vec<(Entity, [f64; 3])> = q.own.iter().map(|(&e, &d)| (e, d)).collect();
    own.sort_by_key(|(e, _)| *e);
    for e in weapons {
        weapon::update_attached_weapon(world, e);
    }
    for (e, mut dues) in own {
        for (i, (method, (repeat, random))) in METHODS.into_iter().zip(TIMING).enumerate() {
            if dues[i] > now || world.get::<Brain>(e).is_none() {
                continue;
            }
            let jitter = if random > 0.0 { crate::rand::unpinned_range(world, method, -random, random) } else { 0.0 };
            dues[i] = now + f64::from(repeat + jitter);
            run_invoke(world, e, method);
        }
        if world.get::<Brain>(e).is_some() {
            world.resource_mut::<Queues>().own.insert(e, dues);
        }
    }
}

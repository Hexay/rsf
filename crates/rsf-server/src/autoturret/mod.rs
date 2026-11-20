//! `AutoTurret`, player-deployed and (live) the `NPCAutoTurret` sentries (on replays those are
//! `clocks::sentry`'s): its schedule (`ServerThink` →
//! `RunScheduledTick`, `ServerDo`, `SendAimDir`), idle sweep, targeting, the attached weapon and
//! its ammo. Power, interference and auth: rsf-io `turret` + `io::turret`. Replays keep vanilla's
//! recorded idle ticks (`clocks::turret`, `replay`). See docs/server/TURRETS.md § Player turrets.

pub mod aim;
pub(crate) mod fire;
pub mod probe_sites;
pub mod replay;
pub mod scan;
mod schedule;
pub mod spin;
mod tick;
mod vector;
pub mod weapon;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

pub use fire::run_delayed_hits;
pub use schedule::{run_invoke, server_init, update};

/// One player turret's server state (vanilla's fields; times on its clocks, [`time`]).
#[derive(Component, Debug, Clone)]
pub struct Brain {
    /// A player turret (not an `NPCAutoTurret`, which only idles here: its targeting is
    /// `clocks::sentry`, on replays).
    pub player: bool,
    pub aim_dir: Vec3,
    target_aim_dir: Vec3,
    next_idle_aim: f64,
    last_tick_time: f32,
    last_sent: Vec3,
    /// `timeSinceLastServerTick`'s start (realtime).
    last_server_tick: f64,
    /// `gunAimPitchOrTotalRotLS` (Merged rig; `default(Quaternion)` until the first aim).
    gun_ls: Quat,
    pub target: Option<Entity>,
    next_vis: f64,
    last_seen: f64,
    last_damage: f64,
    last_scan: f64,
    pub next_shot: f64,
    peek: usize,
    last_offset: Vec3,
    /// Replays: the next unrecorded `RunScheduledTick` (`replay`).
    replay_next_tick: f32,
    /// The `TargetTrigger`'s contents last scan (`OnEntityEnterTrigger`).
    inside: Vec<Entity>,
    /// Inside but refused by a plugin's OnEntityEnter.
    refused: Vec<Entity>,
    contents: rsf_physics::OwnersCache,
    pub weapon: weapon::Attached,
    /// `ViewerCount`, `ControllingViewerId` (the viewer's user id). Turret remote control
    /// (`InitializeControl`/`StopControl`) is not ported: they stay 0/None.
    pub viewer_count: i32,
    pub controlling_viewer: Option<u64>,
    /// `targetVisible`, `authDirty` of a turret with no rsf-io node (`NPCAutoTurret`).
    target_visible: bool,
    auth_dirty: bool,
    /// `numConsecutiveMisses` (`FireGun`).
    misses: u32,
    /// A placeholder while `with_brain` has the real one out.
    taken: bool,
}

impl Brain {
    fn new(player: bool, aim_dir: Vec3) -> Self {
        Self {
            player,
            aim_dir,
            target_aim_dir: crate::math::unity::FORWARD,
            next_idle_aim: 0.0,
            last_tick_time: 0.0,
            last_sent: crate::math::unity::FORWARD,
            last_server_tick: 0.0,
            gun_ls: Quat { x: 0.0, y: 0.0, z: 0.0, w: 0.0 },
            target: None,
            next_vis: 0.0,
            last_seen: 0.0,
            last_damage: 0.0,
            last_scan: 0.0,
            next_shot: 0.0,
            peek: 0,
            last_offset: Vec3::ZERO,
            replay_next_tick: 0.0,
            inside: Vec::new(),
            refused: Vec::new(),
            contents: Default::default(),
            weapon: weapon::Attached::default(),
            viewer_count: 0,
            controlling_viewer: None,
            target_visible: false,
            auth_dirty: false,
            misses: 0,
            taken: false,
        }
    }
}

/// port: AutoTurret.get_IsBeingControlled
#[crate::probe::hit(vector = vector::is_being_controlled)]
pub fn is_being_controlled(b: &Brain) -> bool {
    b.viewer_count > 0 && b.controlling_viewer.is_some()
}

/// `Time.time`: lockstep's frame clock, else the sim's.
pub fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

/// `Time.realtimeSinceStartupAsDouble`.
pub fn realtime(world: &World) -> f64 {
    f64::from(time(world)) + f64::from(world.get_resource::<crate::sim::RealTimeSkew>().map_or(0.0, |s| s.0))
}

/// Replays drive turrets from vanilla's recorded ticks instead.
fn replaying(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.clocks.recorded)
}

/// `e`'s brain, unless `with_brain` has it out.
pub fn brain(world: &World, e: Entity) -> Option<&Brain> {
    world.get::<Brain>(e).filter(|b| !b.taken)
}

fn brain_mut(world: &mut World, e: Entity) -> Option<Mut<'_, Brain>> {
    world.get_mut::<Brain>(e).filter(|b| !b.taken)
}

/// `e`'s brain taken out for `f` (which may touch the rest of the world), then put back. A
/// placeholder holds its slot meanwhile: removing the component would move the entity between
/// tables, reordering every query over turrets.
fn with_brain<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut Brain) -> R) -> Option<R> {
    let held = Brain { taken: true, ..Brain::new(false, Vec3::ZERO) };
    let mut b = std::mem::replace(&mut *brain_mut(world, e)?, held);
    let r = f(world, &mut b);
    if let Ok(mut ent) = world.get_entity_mut(e) {
        match ent.get_mut::<Brain>() {
            Some(mut slot) => *slot = b,
            None => {
                ent.insert(b);
            }
        }
    }
    Some(r)
}

/// port: AutoTurret.OnAttacked's retarget (after `BaseCombatEntity.OnAttacked`).
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &crate::combat::hit::HitInfo) {
    with_brain(world, e, |w, b| scan::on_attacked(w, e, b, info));
}

/// port: AutoTurret.DoServerDestroy's scan-list removal (and `OnDied`'s gun notify).
#[crate::probe::hit]
pub fn on_kill(world: &mut World, e: Entity) {
    spin::on_added_removed(world, e, false);
    if let Some(mut q) = world.get_resource_mut::<schedule::Queues>() {
        q.forget(e);
    }
}

//! `AutoTurret`, player-deployed and (live) the `NPCAutoTurret` sentries (on replays those are
//! `clocks::sentry`'s): its schedule (`ServerThink` →
//! `RunScheduledTick`, `ServerDo`, `SendAimDir`), idle sweep, targeting, the attached weapon and
//! its ammo. Power, interference and auth: rsf-io `turret` + `io::turret`. Replays keep vanilla's
//! recorded idle ticks (`clocks::turret`, `replay`). See docs/server/TURRETS.md § Player turrets.

pub mod aim;
pub mod attach;
pub(crate) mod fire;
pub mod interference_port;
pub mod npc;
pub mod probe_sites;
pub mod replay;
pub mod scan;
pub mod scenario;
pub(crate) mod schedule;
pub mod spin;
mod tick;
pub(crate) mod vector;
mod vector_fields;
pub mod weapon;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

pub use schedule::{run_invoke, run_own_invokes, server_init, update};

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
    /// `gunAimYawRotLS` (Separate rigs only).
    gun_yaw_ls: Quat,
    /// `gunAimInitialPitchOrTotalRot` / `gunAimInitialYawRot`: the rig's baked local rotations, kept
    /// for vectors only (TODO(exact): `geom::gun` takes both as identity).
    gun_init_pitch: Quat,
    gun_init_yaw: Quat,
    /// A sentry's gun (`clocks::sentry::geom::gun_or`).
    pub(crate) gun_ws: Option<Quat>,
    pub target: Option<Entity>,
    next_vis: f64,
    last_seen: f64,
    last_damage: f64,
    last_scan: f64,
    /// port: AutoTurret.get_nextShotTime
    /// port: AutoTurret.set_nextShotTime
    pub next_shot: f64,
    last_shot: f64,
    peek: usize,
    last_offset: Vec3,
    /// Replays: the next unrecorded `RunScheduledTick` (`replay`).
    replay_next_tick: f32,
    /// Replays: vanilla's next `ServerDo` due when the capture has its timer; `None` runs it every frame.
    replay_do_due: Option<f32>,
    /// Replays: `replay_next_tick` is vanilla's `ServerThink` due (`replay::arm_timers`), not the recorded tick's phase.
    replay_think_armed: bool,
    /// The `TargetTrigger`'s contents last scan (`OnEntityEnterTrigger`).
    inside: Vec<Entity>,
    /// Replays: the same as vanilla recorded it, when the capture did.
    recorded: crate::clocks::sentry::trigger::Contents,
    /// Inside but refused by a plugin's OnEntityEnter.
    refused: Vec<Entity>,
    contents: rsf_physics::OwnersCache,
    pub weapon: weapon::Attached,
    /// `ViewerCount`, `ControllingViewerId` (the viewer's user id). Turret remote control
    /// (`InitializeControl`/`StopControl`) is not ported: they stay 0/None.
    /// port: AutoTurret.get_ViewerCount
    pub viewer_count: i32,
    pub controlling_viewer: Option<u64>,
    /// `targetVisible`, `authDirty` of a turret with no rsf-io node (`NPCAutoTurret`).
    target_visible: bool,
    auth_dirty: bool,
    /// `IOEntity.changedCount`, `lastChangeTime` of a turret with no rsf-io node.
    pub(crate) io_changed_count: i32,
    pub(crate) io_last_change_time: f32,
    /// `numConsecutiveMisses` (`FireGun`).
    misses: u32,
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
            gun_yaw_ls: Quat { x: 0.0, y: 0.0, z: 0.0, w: 0.0 },
            gun_init_pitch: Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 },
            gun_init_yaw: Quat { x: 0.0, y: 0.0, z: 0.0, w: 0.0 },
            gun_ws: None,
            target: None,
            next_vis: 0.0,
            last_seen: 0.0,
            last_damage: 0.0,
            last_scan: 0.0,
            next_shot: 0.0,
            last_shot: 0.0,
            peek: 0,
            last_offset: Vec3::ZERO,
            replay_next_tick: 0.0,
            replay_do_due: None,
            replay_think_armed: false,
            inside: Vec::new(),
            recorded: Default::default(),
            refused: Vec::new(),
            contents: Default::default(),
            weapon: weapon::Attached::default(),
            viewer_count: 0,
            controlling_viewer: None,
            target_visible: true,
            auth_dirty: false,
            io_changed_count: 0,
            io_last_change_time: 0.0,
            misses: 0,
        }
    }
}

/// port: AutoTurret.get_IsBeingControlled
/// inlines: AutoTurret.get_ViewerCount
#[crate::probe::hit(vector = vector::is_being_controlled)]
pub fn is_being_controlled(b: &Brain) -> bool {
    b.viewer_count > 0 && b.controlling_viewer.is_some()
}

/// `Time.time`: lockstep's frame clock, else the sim's.
pub fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

/// `Time.realtimeSinceStartupAsDouble`: `Time.time` plus the realtime skew then (a replay's
/// `rt_steps`, else [`crate::sim::RealTimeSkew`]).
pub fn realtime(world: &World) -> f64 {
    let t = time(world);
    f64::from(t) + f64::from(crate::sim::real_skew(world, t))
}

/// Replays drive turrets from vanilla's recorded ticks instead.
fn replaying(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.clocks.recorded)
}

impl crate::probe::ProbeHost for Brain {}

pub fn brain(world: &World, e: Entity) -> Option<&Brain> {
    world.get::<Brain>(e)
}

/// `e`'s brain taken out for `f` (which may touch the rest of the world), then put back.
fn with_brain<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut Brain) -> R) -> Option<R> {
    let _host = crate::probe::host_scope(crate::probe::ent(world, e));
    let mut b = world.get_entity_mut(e).ok()?.take::<Brain>()?;
    let r = f(world, &mut b);
    if let Ok(mut ent) = world.get_entity_mut(e) {
        ent.insert(b);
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

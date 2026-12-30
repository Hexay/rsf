//! `NPCAutoTurret` targeting (bandit camp, outpost and barge sentries): `TargetScan` every frame,
//! `UpdateFacingToTarget`, and `TargetTick` on the turret's 0.2 s `RunScheduledTick` grid,
//! phased from vanilla's recorded idle ticks (the tap records no target ticks). Runs with the
//! idle sweep (`clocks::turret`) on replays only; live sentries are `autoturret`'s brains, which
//! share `fire` and `geom`. See docs/server/TURRETS.md.

pub(crate) mod fire;
pub mod geom;
pub mod scan;
pub mod scan_clock;
pub mod trigger;

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::due::Now;
use super::pins::{ClockPins, Turret};
use super::reads;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::rotation_of;
use crate::entity::player::{Player, flags};
use crate::gather::pins::SpawnPins;
use crate::math::unity;

/// `RunScheduledTick`'s period (`InvokeRepeating(ServerThink, …, 0.2)`).
const TICK: f32 = 0.2;

/// One sentry's targeting state (times on the sim clock, the f64 ones `realtimeSinceStartupAsDouble`).
#[derive(Debug, Clone, Default)]
pub struct Sentry {
    target: Option<Entity>,
    /// `!targetVisible`: the field's initializer is true.
    hidden: bool,
    next_vis: f64,
    next_shot: f32,
    seen: f64,
    damaged: f64,
    clock: scan_clock::ScanClock,
    misses: u32,
    peek: usize,
    last_offset: Vec3,
    next_tick: f32,
    /// `geom::total`'s gun; the last `ServerDo` (sim clock).
    gun: Option<rsf_physics::Quat>,
    last_do: f32,
    /// The capture holds this sentry's `UpdateAiming` steps.
    recorded_steps: bool,
    /// The `TargetTrigger`'s contents at the last physics step (`OnEntityEnterTrigger` sets `authDirty`).
    inside: Vec<Entity>,
    /// The same as vanilla recorded it, when the capture did.
    recorded: Option<trigger::Contents>,
    /// Inside but refused by a plugin's OnEntityEnter.
    refused: Vec<Entity>,
    contents: rsf_physics::OwnersCache,
}

/// Sentries keyed by net id, and each sleeper's sleep start (userid; first seen asleep: a
/// loaded sleeper's vanilla `sleepStartTime` is not saved).
#[derive(Debug, Clone, Default)]
pub struct Sentries {
    pub by_id: HashMap<u64, Sentry>,
    asleep_since: HashMap<u64, f32>,
    /// `trigger::recorded`, asked once: the replay takes the records as it goes.
    recorded_triggers: Option<bool>,
}

impl Sentries {
    /// Whether the turrets' triggers follow vanilla's recorded entries.
    pub(crate) fn follow_triggers(&mut self, reads: &HashMap<String, std::collections::VecDeque<super::pins::Tick>>) -> bool {
        *self.recorded_triggers.get_or_insert_with(|| trigger::recorded(reads))
    }

    pub fn has_target(&self, world: &World, id: u64) -> bool {
        self.by_id.get(&id).is_some_and(|s| scan::has_target(world, s))
    }
}

/// `AutoTurret.ServerInit` of a sentry spawned in a recorded window: `TargetScan` runs from the next physics step on, before
/// the first recorded tick (whose `aim0` is this zero `aimDir`).
pub fn spawned(world: &mut World, e: Entity) {
    let restored = world.contains_resource::<crate::stability::LoadingSave>() || world.get::<crate::entity::saved::Restored>(e).is_some();
    let Some(id) = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0).filter(|_| !restored && geom::rig(world, e).is_some()) else {
        return;
    };
    let clock = scan_clock::ScanClock::spawned(super::fixed::fixed_time(world));
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>().filter(|p| p.clocks.recorded) else { return };
    pins.clocks.turrets.insert(id, Turret { aim: Vec3::ZERO, target: unity::FORWARD, last_sent: unity::FORWARD });
    pins.clocks.sentries.by_id.insert(id, Sentry { clock, ..Default::default() });
}

/// A recorded `RunScheduledTick` at `at` (`real` then): with a target ours runs `TargetTick` (true), else the
/// caller runs the recorded `IdleTick`.
pub fn scheduled_tick(world: &mut World, e: Entity, id: u64, st: &Turret, all: &mut Sentries, (at, real): (f32, f64)) -> bool {
    let Some(rig) = geom::rig(world, e) else { return false };
    let s = all.by_id.entry(id).or_default();
    s.next_tick = at + TICK;
    if !scan::has_target(world, s) {
        return false;
    }
    fire::target_tick(world, e, rig, st, s, (at, real));
    true
}

/// Every frame: each sentry's `TargetScan`, `ServerDo` (its recorded steps in `real_read`), and its unrecorded target ticks.
pub fn frame(world: &mut World, c: &mut ClockPins, now: Now) {
    let ClockPins { turrets, sentries: all, real_read: steps, frame_tts, rt_steps, .. } = c;
    let rec = scan_clock::Recorded::of(world, frame_tts, rt_steps);
    let recorded_triggers = all.follow_triggers(steps);
    track_sleepers(world, &mut all.asleep_since, now.game);
    let asleep = all.asleep_since.clone();
    let asleep_for = move |w: &World, t: Entity| {
        let p = w.get::<Player>(t).filter(|p| p.has(flags::SLEEPING))?;
        asleep.get(&p.userid).map(|&since| now.game - since)
    };
    let mut ids: Vec<u64> = turrets.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let (Some(e), Some(st)) = (super::entity(world, id), turrets.get_mut(&id)) else { continue };
        let Some(rig) = geom::rig(world, e) else { continue };
        let s = all.by_id.entry(id).or_default();
        let mut steps = steps.get_mut(&id.to_string());
        if recorded_triggers {
            let held = s.recorded.get_or_insert_default();
            if let Some(q) = steps.as_deref_mut() {
                held.follow(world, &mut s.clock, q, now.game);
            }
        }
        scan::target_scan(world, e, rig, st, s, (now.game, rec), &asleep_for);
        s.recorded_steps |= steps.as_ref().is_some_and(|q| reads::has_aim_steps(q));
        if !s.recorded_steps {
            face_target(world, e, rig, st, s);
            turn(world, e, rig, st, s, now.game - s.last_do);
            s.last_do = now.game;
        }
        if scan::has_target(world, s) && s.next_tick > 0.0 && s.next_tick <= now.game {
            s.next_tick += TICK;
            fire::target_tick(world, e, rig, st, s, (now.game, rec.real(now.game)));
        }
        if s.recorded_steps {
            // vanilla's ServerDo is a LateUpdate invoke: after the frame's scan and tick
            face_target(world, e, rig, st, s);
            for step in steps.map(|q| reads::aim_steps(q, now)).unwrap_or_default() {
                tracing::debug!("sentry {id} at {}: gun {:?} aim {:?}, vanilla {step:?}", now.game, s.gun, st.aim);
                turn(world, e, rig, st, s, step.first().copied().unwrap_or_default());
            }
        }
    }
}

/// `UpdateAiming` after a `ServerDo` of `dt`: every 0.03–0.05 s in vanilla, here every frame unless its steps are recorded.
fn turn(world: &World, e: Entity, rig: &geom::Rig, st: &Turret, s: &mut Sentry, dt: f32) {
    let speed = geom::aim_speed(scan::has_target(world, s));
    geom::update_aiming(rig, rotation_of(world, e), &mut s.gun, st.aim, speed, dt);
}

/// port: AutoTurret.UpdateFacingToTarget (no ballistic ammo on the sentries), its `UpdateAiming` is [`turn`].
#[crate::probe::hit]
fn face_target(world: &World, e: Entity, rig: &geom::Rig, st: &mut Turret, s: &Sentry) {
    if let Some(t) = s.target.filter(|_| !s.hidden) {
        let eye = geom::eye(world, e, rig, s.gun(world, e, rig, st.aim));
        let mut at = scan::aim_offset(world, t);
        if s.peek != 0 {
            at = at + unity::normalized_v(at - eye).cross(Vec3::UP) * scan::VISIBILITY_OFFSETS[s.peek];
        }
        st.aim = unity::normalized_v(at - eye);
    }
}

impl Sentry {
    pub(crate) fn gun(&self, world: &World, e: Entity, rig: &geom::Rig, aim: Vec3) -> rsf_physics::Quat {
        geom::total(rig, rotation_of(world, e), self.gun, aim)
    }
}

fn track_sleepers(world: &mut World, since: &mut HashMap<u64, f32>, now: f32) {
    crate::entity::net_cached::with_query::<&Player, (), _>(world, |q, world| {
        for p in q.iter(world) {
            if p.has(flags::SLEEPING) {
                since.entry(p.userid).or_insert(now);
            } else {
                since.remove(&p.userid);
            }
        }
    });
}

/// port: AutoTurret.OnAttacked's retarget (after `BaseCombatEntity.OnAttacked`): an attacker
/// that is no turret, SAM site or gun trap becomes the target. Sentries have no auth list.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &HitInfo) {
    if geom::rig(world, e).is_none() {
        return;
    }
    let id = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
    let Some(mut s) = world.get_resource_mut::<SpawnPins>().filter(|p| p.clocks.recorded).map(|mut p| p.clocks.sentries.by_id.remove(&id).unwrap_or_default()) else {
        return;
    };
    let by = info.initiator.filter(|&i| world.get_entity(i).is_ok());
    let excluded = by.is_some_and(|i| ["AutoTurret", "SamSite", "GunTrap"].iter().any(|c| crate::deployable::ctx::is(world, i, c)));
    if (!scan::has_target(world, &s) || s.hidden) && !excluded {
        let now = world.resource::<crate::sim::SimTime>().seconds();
        let combat = by.filter(|&i| world.get::<Player>(i).is_some() || world.get::<crate::combat::hurt::Combat>(i).is_some());
        let aim = world.resource::<SpawnPins>().clocks.turrets.get(&id).filter(|_| crate::entity::id_pins::vanilla_rows(world, id)).map(|t| t.aim);
        let real = f64::from(now) + f64::from(crate::sim::real_skew(world, now));
        scan::set_target(world, e, &mut s, combat, real, aim);
        s.damaged = real;
    }
    world.resource_mut::<SpawnPins>().clocks.sentries.by_id.insert(id, s);
}

//! `NPCAutoTurret` targeting (bandit camp, outpost and barge sentries): `TargetScan` every frame,
//! `UpdateFacingToTarget`, and `TargetTick` on the turret's 0.2 s `RunScheduledTick` grid,
//! phased from vanilla's recorded idle ticks (the tap records no target ticks). Runs with the
//! idle sweep (`clocks::turret`) on replays only; live sentries are `autoturret`'s brains, which
//! share `fire` and `geom`. See docs/server/TURRETS.md.

pub(crate) mod fire;
pub(crate) mod geom;
pub mod scan;

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::pins::Turret;
use crate::combat::hit::HitInfo;
use crate::entity::player::{Player, flags};
use crate::gather::pins::SpawnPins;
use crate::math::unity;

/// `RunScheduledTick`'s period (`InvokeRepeating(ServerThink, …, 0.2)`).
const TICK: f32 = 0.2;

/// One sentry's targeting state (times on the sim clock).
#[derive(Debug, Clone, Default)]
pub struct Sentry {
    target: Option<Entity>,
    visible: bool,
    next_vis: f32,
    next_shot: f32,
    seen: f32,
    damaged: f32,
    scanned: f32,
    auth_dirty: bool,
    misses: u32,
    peek: usize,
    last_offset: Vec3,
    next_tick: f32,
    /// `geom::gun_or`'s gun; the last `ServerDo` (sim clock).
    gun: Option<rsf_physics::Quat>,
    last_do: f32,
    /// The `TargetTrigger`'s contents last frame (`OnEntityEnterTrigger` sets `authDirty`).
    inside: Vec<Entity>,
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
}

impl Sentries {
    pub fn has_target(&self, world: &World, id: u64) -> bool {
        self.by_id.get(&id).is_some_and(|s| scan::has_target(world, s))
    }
}

/// A recorded `RunScheduledTick` at `at`: with a target ours runs `TargetTick` (true), else the
/// caller runs the recorded `IdleTick`.
pub fn scheduled_tick(world: &mut World, e: Entity, id: u64, st: &Turret, all: &mut Sentries, at: f32) -> bool {
    let Some(rig) = geom::rig(world, e) else { return false };
    let s = all.by_id.entry(id).or_default();
    s.next_tick = at + TICK;
    if !scan::has_target(world, s) {
        return false;
    }
    fire::target_tick(world, e, rig, st, s, at);
    true
}

/// Every frame: each sentry's `TargetScan`, `ServerDo`, and its unrecorded target ticks.
pub fn frame(world: &mut World, turrets: &mut HashMap<u64, Turret>, all: &mut Sentries, now: f32) {
    track_sleepers(world, &mut all.asleep_since, now);
    let asleep = all.asleep_since.clone();
    let asleep_for = move |w: &World, t: Entity| {
        let p = w.get::<Player>(t).filter(|p| p.has(flags::SLEEPING))?;
        asleep.get(&p.userid).map(|&since| now - since)
    };
    let mut ids: Vec<u64> = turrets.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let (Some(e), Some(st)) = (super::entity(world, id), turrets.get_mut(&id)) else { continue };
        let Some(rig) = geom::rig(world, e) else { continue };
        let s = all.by_id.entry(id).or_default();
        scan::target_scan(world, e, rig, st, s, now, &asleep_for);
        update_facing(world, e, rig, st, s, now);
        if scan::has_target(world, s) && s.next_tick > 0.0 && s.next_tick <= now {
            s.next_tick += TICK;
            fire::target_tick(world, e, rig, st, s, now);
        }
    }
}

/// port: AutoTurret.UpdateFacingToTarget (no ballistic ammo on the sentries) + `UpdateAiming`;
/// `ServerDo` runs every 0.03–0.05 s, here every frame (det frames: vanilla's own).
#[crate::probe::hit]
fn update_facing(world: &World, e: Entity, rig: &geom::Rig, st: &mut Turret, s: &mut Sentry, now: f32) {
    if let Some(t) = s.target.filter(|_| s.visible) {
        let eye = geom::eye(world, e, rig, geom::gun_or(s.gun, st.aim));
        let mut at = scan::aim_offset(world, t);
        if s.peek != 0 {
            at = at + unity::normalized_v(at - eye).cross(Vec3::UP) * scan::VISIBILITY_OFFSETS[s.peek];
        }
        st.aim = unity::normalized_v(at - eye);
    }
    let dt = now - s.last_do;
    s.last_do = now;
    let speed = geom::aim_speed(scan::has_target(world, s));
    geom::update_aiming(&mut s.gun, st.aim, speed, dt);
}

impl Sentry {
    pub(crate) fn gun(&self, aim: Vec3) -> rsf_physics::Quat {
        geom::gun_or(self.gun, aim)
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
    if (!scan::has_target(world, &s) || !s.visible) && !excluded {
        let now = world.resource::<crate::sim::SimTime>().seconds();
        let combat = by.filter(|&i| world.get::<Player>(i).is_some() || world.get::<crate::combat::hurt::Combat>(i).is_some());
        let aim = world.resource::<SpawnPins>().clocks.turrets.get(&id).filter(|_| crate::entity::id_pins::vanilla_rows(world, id)).map(|t| t.aim);
        scan::set_target(world, e, &mut s, combat, now, aim);
        s.damaged = now;
    }
    world.resource_mut::<SpawnPins>().clocks.sentries.by_id.insert(id, s);
}

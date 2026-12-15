//! The age `PersistentTimer` (id 1, `LivestockAnimal.InitAging`: `onStarted` = OnAgeTimerStarted,
//! `onElapsed` = OnAgeTimerElapsed) as `timers::Persistent`. `DecayStarted` lives on the record
//! (`livestockAnimal.decayStarted`), which the save carries.

use bevy_ecs::prelude::*;
use rsf_ai::livestock::specials::Specials;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LivestockAnimal, PersistentTimer};

use super::Timer;
use super::timers::Persistent;
use super::world_env::{Outputs, WorldEnv};
use crate::entity::invoke::Invoke;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable};

/// `LivestockAnimal.AgeTimerId`.
pub const AGE_TIMER: i32 = 1;
const TIMER: Persistent = Persistent { id: AGE_TIMER, fire: Invoke::Livestock(Timer::Age) };

fn record(world: &mut World, e: Entity) -> Option<Mut<'_, Box<LivestockAnimal>>> {
    let r = world.get_mut::<Restored>(e)?;
    Some(Mut::map_unchanged(r, |r| r.0.livestock_animal.get_or_insert_with(Default::default)))
}

pub(super) fn decay_started(world: &World, e: Entity) -> bool {
    world.get::<Restored>(e).and_then(|r| r.0.livestock_animal.as_deref()).is_some_and(|l| l.decay_started)
}

/// `DecayStarted = true`.
pub(super) fn set_decay_started(world: &mut World, e: Entity) {
    if let Some(mut l) = record(world, e) {
        l.decay_started = true;
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.RefreshHusbandryClocks — the leadable branch: `DecayStarted = true`,
/// then `StartAgeTimerIfIdle`, at the caller's `Time.time` `now`.
#[crate::probe::hit]
pub fn on_leadable(world: &mut World, e: Entity, now: f32) {
    set_decay_started(world, e);
    start_if_idle(world, e, now);
}

/// port: Rust.Ai.Gen2.LivestockAnimal.StartAgeTimerIfIdle — `IsAging && !ageTimer.IsRunning`:
/// rsf-ai's StartAgeTimer (its draw at the animal's tagged site) on the animal as loaded.
#[crate::probe::hit]
fn start_if_idle(world: &mut World, e: Entity, now: f32) {
    if TIMER.is_running(world, e) {
        return;
    }
    let cv = super::convars::of(world);
    let started = decay_started(world, e);
    let uid = world.get::<Networkable>(e).map(|n| n.id.0);
    let timers = crate::rand::with_scope(world, uid, |world| {
        let mut l = super::lifecycle::loaded(world, e, &mut Specials::default())?;
        l.decay_started = started;
        let mut env = WorldEnv { world, e, night: false, writes: false, pre_spawn: false, out: Outputs::default() };
        l.start_age_timer_if_idle(&mut env, &cv);
        Some(env.out.timers)
    });
    // `now` is vanilla's Time.time (the credit's); the timer runs on ours' clock like every invoke
    let sim = crate::clocks::vanilla::sim_at(world, f64::from(now)) as f32;
    for (_, secs) in timers.into_iter().flatten().filter(|t| t.0 == AGE_TIMER) {
        start(world, e, sim, secs);
    }
}

/// The age timer's `Start` from `now`, then `onStarted` = OnAgeTimerStarted (`DecayStarted = true`).
pub fn start(world: &mut World, e: Entity, now: f32, duration: f32) {
    TIMER.start(world, e, now, duration);
    set_decay_started(world, e);
}

/// port: PersistentTimer.Fire of the age timer → OnAgeTimerElapsed: `DecayStarted = true`, then
/// rsf-ai's AdvanceAgeStage when alive and `AgingEnabled` (an adult: DieOfOldAge's `Die()`).
#[crate::probe::hit]
pub fn fire(world: &mut World, e: Entity) {
    set_decay_started(world, e);
    let cv = super::convars::of(world);
    let uid = world.get::<Networkable>(e).map(|n| n.id.0);
    crate::rand::with_scope(world, uid, |world| {
        let Some(mut l) = super::lifecycle::live(world, e) else { return };
        let mut env = WorldEnv { world, e, night: false, writes: true, pre_spawn: false, out: Outputs::default() };
        l.on_age_timer_elapsed(&mut env, &cv);
    });
}

/// port: PersistentTimerSet.Load of the age timer (`LivestockAnimal.Load`, fromDisk): a running one
/// starts again for what was left, a spent one runs `onElapsed`.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    let Some(t) = disk.livestock_animal.as_deref().and_then(|l| l.timers.iter().find(|t| t.id == AGE_TIMER)) else { return };
    if t.remaining > 0.0 {
        let now = world.resource::<crate::sim::SimTime>().seconds();
        start(world, e, now, t.remaining);
    } else {
        fire(world, e);
    }
}

/// The age timer's save entry: the loaded record's is dropped (a pending invoke is the timer).
pub fn save(world: &World, uid: u64, time: f32, timers: &mut Vec<PersistentTimer>) {
    let Some(e) = world.resource::<NetIndex>().0.get(&NetId(uid)).copied() else { return };
    timers.retain(|t| t.id != AGE_TIMER);
    TIMER.save(world, e, time, timers);
}

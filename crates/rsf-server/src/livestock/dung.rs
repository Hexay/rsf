//! The dung `PersistentTimer` (id 4, `LivestockAnimal.InitDung`: `onElapsed` = DropDung) of a fresh
//! spawn, as `timers::Persistent`. A loaded record's runs on its saved entry (`persist::clocks`:
//! `clocks::dung_restart`'s pinned restarts).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PersistentTimer;

use super::Timer;
use super::timers::Persistent;
use super::world_env::{Outputs, WorldEnv};
use crate::entity::invoke::Invoke;
use crate::entity::{NetId, NetIndex, Networkable};

/// `LivestockAnimal.DungTimerId`.
pub const DUNG_TIMER: i32 = 4;
pub(super) const TIMER: Persistent = Persistent { id: DUNG_TIMER, fire: Invoke::Livestock(Timer::Dung) };

/// `dungTimer.Start(duration)` from `now` (rsf-ai's StartDungTimer drew the duration).
pub fn start(world: &mut World, e: Entity, now: f32, duration: f32) {
    TIMER.start(world, e, now, duration);
}

/// port: PersistentTimer.Fire of the dung timer → rsf-ai's DropDung (`CanDung` → SpawnDung, then
/// StartDungTimer's restart) on the animal as it stands now.
#[crate::probe::hit]
pub fn fire(world: &mut World, e: Entity) {
    let cv = super::convars::of(world);
    let uid = world.get::<Networkable>(e).map(|n| n.id.0);
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let timers = crate::rand::with_scope(world, uid, |world| {
        let mut l = super::lifecycle::live(world, e)?;
        let mut env = WorldEnv { world, e, night: false, writes: false, pre_spawn: false, out: Outputs::default() };
        l.drop_dung(&mut env, &cv);
        Some(env.out.timers)
    });
    for (_, secs) in timers.into_iter().flatten().filter(|t| t.0 == DUNG_TIMER) {
        start(world, e, now, secs);
    }
}

/// The dung timer's save entry while its invoke is pending.
pub fn save(world: &World, uid: u64, time: f32, timers: &mut Vec<PersistentTimer>) {
    let Some(e) = world.resource::<NetIndex>().0.get(&NetId(uid)).copied() else { return };
    TIMER.save(world, e, time, timers);
}

//! The dung `PersistentTimer` (id 4, `LivestockAnimal.InitDung`: `onElapsed` = DropDung) of a fresh
//! spawn, as `timers::Persistent`. A loaded record's runs on its saved entry (`persist::clocks`:
//! `clocks::dung_restart`'s pinned restarts).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PersistentTimer;

use super::Timer;
use super::timers::Persistent;
use crate::entity::invoke::Invoke;
use crate::entity::{NetId, NetIndex};

/// `LivestockAnimal.DungTimerId`.
pub const DUNG_TIMER: i32 = 4;
const TIMER: Persistent = Persistent { id: DUNG_TIMER, fire: Invoke::Livestock(Timer::Dung) };

/// `dungTimer.Start(duration)` from `now` (rsf-ai's StartDungTimer drew the duration).
pub fn start(world: &mut World, e: Entity, now: f32, duration: f32) {
    TIMER.start(world, e, now, duration);
}

/// port: PersistentTimer.Fire of the dung timer → LivestockAnimal.DropDung.
// TODO(exact): DropDung (`CanDung` → SpawnDung, then StartDungTimer's restart and its draw) is not ported
#[crate::probe::hit]
pub fn fire(world: &mut World, e: Entity) {
    tracing::debug!(target: "rsf_server::validate", "livestock {e:?}: dung timer elapsed; DropDung not ported");
}

/// The dung timer's save entry while its invoke is pending.
pub fn save(world: &World, uid: u64, time: f32, timers: &mut Vec<PersistentTimer>) {
    let Some(e) = world.resource::<NetIndex>().0.get(&NetId(uid)).copied() else { return };
    TIMER.save(world, e, time, timers);
}

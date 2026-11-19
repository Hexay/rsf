//! The Gen2 FSM work queues (`FSMComponent.defaultWorkQueue`, `CritterAnimalFSM.critterWorkQueue`):
//! `RunList` stops on a wall-clock budget, so a costly tick (a wake) leaves the FSMs after it to
//! the next frame. Live, every queued FSM runs each frame; a replay skips those vanilla's run left
//! (`clock_ticks.fsm_skip`, tap FsmQueueTap). Locomotion and montages are per frame either way.

use bevy_ecs::prelude::*;

use crate::clocks::grid::REACH;
use crate::gather::pins::SpawnPins;

/// port: PersistentObjectWorkQueue.RunList — whether `uid`'s `TickFSMWorkQueue.RunJob` (senses
/// + FSM tick) runs in the frame at vanilla time `now`: not when vanilla's budget stopped the
/// frame's run before it.
#[crate::probe::hit]
pub(super) fn runs(world: &mut World, uid: u64, now: f64) -> bool {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return true };
    let Some(q) = pins.clocks.fsm_skip.get_mut(&uid.to_string()) else { return true };
    let reach = REACH.as_secs_f64();
    let at = |t: &crate::clocks::pins::Tick| t.tt.map(|b| f64::from(f32::from_bits(b)));
    while q.front().and_then(at).is_some_and(|t| t < now - reach) {
        q.pop_front();
    }
    q.front().and_then(at).is_none_or(|t| t > now + reach)
}

//! `Buoyancy.CheckSleepState` on bags and corpses: every 5 ± 1 s it puts a sleeping body to
//! sleep and disables itself; at the next check, with a player within 100 m, it wakes the body
//! (`Rigidbody.WakeUp`). So a resting bag stirs about every 10 s, and so does whatever it touches.
//! The interval draws are unrecorded: a replay wakes the body where vanilla's recorded track
//! starts moving again after a rest (`reference::due_wakes`). Without a replay: not modelled.

use bevy_ecs::prelude::*;

use super::kinds::{self, Kind};
use super::{PhysxBody, Scene};

pub fn pinned_wakes(world: &mut World) {
    for e in super::reference::due_wakes(world) {
        if !matches!(kinds::kind(world, e), Some(Kind::Bag(_) | Kind::Corpse(_))) {
            continue;
        }
        let Some(&PhysxBody::Live { id, asleep: true }) = world.get::<PhysxBody>(e) else { continue };
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        s.world.wake(id);
        drop(s);
        tracing::debug!(target: "physx_trace", "buoyancy wake {e:?}");
        world.entity_mut(e).insert(PhysxBody::Live { id, asleep: false });
    }
}

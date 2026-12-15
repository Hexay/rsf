//! The unseen herd's FSM decisions, replayed (replays only: `rsf.pins` `clock_ticks`
//! `herd_state`/`herd_flag`, tools/tap HerdTap). `LivestockAnimal`'s FSM picks where to wander,
//! graze, rest and breed with `UnityEngine.Random`, senses and the navmesh, none of which ours has,
//! and a herd no client watches sends nothing for `animal::puppet` to pin. So the decisions are
//! pinned as vanilla took them: each state entry steps the animal to the pose it held then, and
//! each flag change runs the ported setter. A seen animal's sends stay with `animal::puppet`.

use bevy_ecs::prelude::*;

use crate::base::flags;
use crate::clocks::pins::Tick;
use crate::entity::groups::switch_group;
use crate::entity::network::send_network_group_change;
use crate::entity::regroup::grid_group;
use crate::entity::saved::LimitNetworking;
use crate::entity::{Transform, colliders};
use crate::math::Vec3;

/// The flags the FSM's setters own: Grazing (Reserved8), Sleeping (11), Mating (12), Drinking
/// (13), Resting (14), Frisky (15), LyingIn (17).
const FSM_FLAGS: i32 = 0x1_0000 | 0x8_0000 | 0x20_0000 | 0x40_0000 | 0x400_0000 | 0x800_0000 | 0x2000_0000;

pub(super) fn vec3(b: [u32; 3]) -> Vec3 {
    Vec3::new(f32::from_bits(b[0]), f32::from_bits(b[1]), f32::from_bits(b[2]))
}

/// Where an unseen animal spawned: the pose of its recorded `WaitForNavMesh` entry, the FSM's
/// first state (a `State_Nothing` its `InitShared` sets: LivestockAnimalFSM.cs `SetState(state_Nothing2)`).
pub fn spawn_pose(world: &World, id: u64) -> Option<(Vec3, Vec3)> {
    crate::entity::id_pins::vanilla_rows(world, id).then_some(())?;
    let t = world.get_resource::<crate::gather::pins::SpawnPins>()?.clocks.herd_state.get(&id.to_string())?.front()?;
    (t.state.as_deref() == Some("WaitForNavMesh")).then_some((vec3(t.pos?), vec3(t.rot?)))
}

/// One FSM flag bit, else `None`.
pub fn fsm_bit(bit: i32) -> Option<i32> {
    (bit.count_ones() == 1 && bit & FSM_FLAGS == bit).then_some(bit)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.SetGrazing/
/// SetLyingIn — `SetNetworkedFlag` when the flag changes. Not ported: the head-down and getting-up
/// animation timers (`headComingUpFor`, `poseHeldFor`, `StartGettingUp`), unsaved and unsent.
/// port: Rust.Ai.Gen2.LivestockAnimal.SetDrinking
/// port: Rust.Ai.Gen2.LivestockAnimal.SetSleeping
/// port: Rust.Ai.Gen2.LivestockAnimal.SetMating
/// port: Rust.Ai.Gen2.LivestockAnimal.SetResting
/// port: Rust.Ai.Gen2.LivestockAnimal.SetFrisky
#[crate::probe::hit]
pub fn set_flag(world: &mut World, id: u64, tick: &Tick) {
    let Some(e) = crate::entity::id_pins::pinned_entity(world, id) else { return };
    let (Some(bit), Some(on)) = (tick.bit.and_then(fsm_bit), tick.on) else { return };
    set_networked_flag(world, e, bit, on);
}

/// `SetNetworkedFlag` / `SetFlag(…, SendNetworkUpdate)` on a livestock animal. A seen animal's
/// update is already the puppet's pinned snapshot, so it is set unsent.
pub fn set_networked_flag(world: &mut World, e: Entity, bit: i32, on: bool) {
    let id = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
    if crate::animal::puppet::is_puppet(world, id) {
        flags::set_local(world, e, bit, on);
    } else {
        flags::set(world, e, bit, on);
    }
}

/// Pinned: an FSM state entry — the animal stands where vanilla's did then (its movement in
/// between is the navmesh agent's, not ported); it changes network-grid group as it goes. A
/// puppet takes the pose unsent (its group and sends stay its pins'): its last snapshot can be
/// older than the FSM's last state entry (hunt-12: 41 end poses).
pub fn enter_state(world: &mut World, id: u64, tick: &Tick) {
    let (Some(e), Some(pos), Some(rot)) = (crate::entity::id_pins::pinned_entity(world, id), tick.pos, tick.rot) else { return };
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = vec3(pos);
        tf.rotation = vec3(rot);
    }
    colliders::move_colliders(world, e);
    if crate::animal::puppet::is_puppet(world, id) || world.get::<LimitNetworking>(e).is_some() {
        return;
    }
    let group = grid_group(world, e);
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
}

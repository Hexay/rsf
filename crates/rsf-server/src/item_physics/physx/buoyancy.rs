//! `Buoyancy.CheckSleepState` (every 5 ± 1 s, lockstep's invoke) and the `Sleep` / `Wake` it
//! invokes: a sleeping body (or one 6 s in water with no player within 100 m) gets `Sleep`, which
//! sleeps the Rigidbody and disables the Buoyancy; a disabled one wakes when its body moves or a
//! player comes near. Off lockstep a replay wakes a resting bag or corpse where vanilla's recorded
//! track starts moving again (`reference::due_wakes`).

use bevy_ecs::prelude::*;

use super::kinds::{self, Kind};
use super::{PhysxBody, Scene};
use crate::deployable::ctx::is;
use crate::entity::invoke_handler::invoke_randomized;

pub const SLEEP: &str = "Buoyancy.Sleep";
pub const WAKE: &str = "Buoyancy.Wake";

pub fn pinned_wakes(world: &mut World) {
    for e in super::reference::due_wakes(world) {
        if !matches!(kinds::kind(world, e), Some(Kind::Bag(_) | Kind::Corpse(_))) {
            continue;
        }
        let Some(&PhysxBody::Live { id, asleep: true }) = world.get::<PhysxBody>(e) else { continue };
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        s.world.wake(id);
        tracing::debug!(target: "physx_trace", "buoyancy wake {e:?}");
        world.entity_mut(e).insert(PhysxBody::Live { id, asleep: false });
    }
}

/// `base.enabled` is false: `Sleep` ran and `Wake` hasn't.
pub(super) fn disabled(s: &Scene, e: Entity) -> bool {
    s.buoyancy_off.contains(&e)
}

/// `rigidBody.isKinematic` of a held body: only `Tugboat.BuoyancySleep` sets it.
fn kinematic(world: &World, s: &Scene, e: Entity) -> bool {
    disabled(s, e) && is(world, e, "Tugboat")
}

/// `buoyancy.submergedFraction` of a held body.
pub fn submerged_fraction(world: &World, e: Entity) -> Option<f32> {
    Some(world.get_non_send::<Scene>()?.buoyancy.get(&e)?.submerged)
}

/// `buoyancy.timeOutOfWater` of a held body.
pub fn time_out_of_water(world: &World, e: Entity) -> Option<f32> {
    Some(world.get_non_send::<Scene>()?.buoyancy.get(&e)?.time_out_of_water)
}

/// `MotorRowboat.EngineToggle`'s `rigidBody.WakeUp()` and `buoyancy.Wake()`, which wakes it too.
pub fn engine_started(world: &mut World, e: Entity) {
    if matches!(world.get::<PhysxBody>(e), Some(PhysxBody::Live { .. })) {
        wake(world, e);
    }
}

/// port: Buoyancy.CheckSleepState
/// TODO(exact): an unadopted saved body's sleep state (`item_physics::is_sleeping`); HasLocalPlayers at a child Buoyancy's own position (ours: the
/// root's); a free item's `timeInWater` and `DoCycle(forced: true)` (only held boats run the cycle).
#[crate::probe::hit]
pub fn check_sleep_state(world: &mut World, e: Entity) {
    // `rigidBody == null`: neither a PhysX body nor a kind PhysX would make one
    if world.get::<PhysxBody>(e).is_none() && kinds::kind(world, e).is_none() {
        return;
    }
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let asleep = crate::item_physics::is_sleeping(world, e) || kinematic(world, s, e);
    let (enabled, time_in_water) = (!disabled(s, e), s.buoyancy.get(&e).map_or(0.0, |b| b.time_in_water));
    let Some(pos) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    let local = crate::entity::close_connections::has_close_connections(world, pos, 100.0);
    let mut sleep = asleep || (!local && time_in_water > 6.0);
    if is(world, e, "BaseVehicle") && crate::base::flags::has(world, e, crate::base::flags::ON) {
        sleep = false;
    }
    if enabled && sleep {
        return invoke_randomized(world, e, SLEEP, 0.0, -1.0, 0.0);
    }
    if !enabled && local && had_players(world, e, None) == Some(false) {
        super::buoyancy_cycle::forced(world, e);
    }
    if !enabled && (!asleep || local) {
        invoke_randomized(world, e, WAKE, 0.0, -1.0, 0.0);
    }
    had_players(world, e, Some(local));
}

/// `hadLocalPlayers` of a held boat, then set to `now`.
fn had_players(world: &mut World, e: Entity, now: Option<bool>) -> Option<bool> {
    let mut s = world.get_non_send_mut::<Scene>()?;
    let had = &mut s.buoyancy.get_mut(&e)?.had_players;
    let before = *had;
    *had = now.unwrap_or(before);
    Some(before)
}

/// port: Buoyancy.Sleep
#[crate::probe::hit]
pub fn sleep(world: &mut World, e: Entity) {
    set_body(world, e, true);
}

/// port: Buoyancy.Wake
#[crate::probe::hit]
pub fn wake(world: &mut World, e: Entity) {
    set_body(world, e, false);
}

/// port: BaseVehicle.VehicleFixedUpdate's `prevSleeping` — a boat or submarine whose body woke since its last fixed step:
/// `OnServerWake`, `buoyancy.Wake()`.
#[crate::probe::hit]
pub fn server_wakes(world: &mut World) {
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let vehicles: Vec<(Entity, u32)> = s
        .buoyancy
        .keys()
        .filter_map(|&e| match world.get::<PhysxBody>(e) {
            Some(&PhysxBody::Live { id, .. }) if is(world, e, "BaseBoat") || is(world, e, "BaseSubmarine") => Some((e, id)),
            _ => None,
        })
        .collect();
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let asleep = vehicles.iter().filter(|&&(_, id)| s.world.state(id).sleeping == 1).map(|&(e, _)| e).collect();
    let before = std::mem::replace(&mut s.prev_sleeping, asleep);
    let woke: Vec<Entity> = vehicles.iter().map(|&(e, _)| e).filter(|e| before.contains(e) && !s.prev_sleeping.contains(e)).collect();
    for e in woke {
        wake(world, e);
    }
}

/// `forEntity.BuoyancySleep/Wake` (base: false → the Rigidbody's `Sleep` / `WakeUp`), then `enabled`.
/// `Tugboat.BuoyancySleep` / `BuoyancyWake`: `SetToKinematic` / `SetToNonKinematic`.
/// TODO(exact): the overrides of PlayerCorpse (its ragdoll) and PlayerBoat only toggle `enabled` here.
fn set_body(world: &mut World, e: Entity, asleep: bool) {
    let tugboat = is(world, e, "Tugboat");
    let overridden = ["PlayerCorpse", "PlayerBoat"].iter().any(|t| is(world, e, t));
    let body = match world.get::<PhysxBody>(e) {
        Some(&PhysxBody::Live { id, .. }) if !overridden => Some(id),
        _ => None,
    };
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    if let Some(id) = body {
        if tugboat {
            s.world.set_kinematic(id, asleep);
        }
        if asleep { s.world.sleep(id) } else { s.world.wake(id) }
    }
    if asleep { s.buoyancy_off.insert(e) } else { s.buoyancy_off.remove(&e) };
    if let Some(id) = body {
        world.entity_mut(e).insert(PhysxBody::Live { id, asleep });
    }
}

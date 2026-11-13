//! The turret's `ITurretNotify` gun, `SpinUpWeapon` (the minigun): `WarmupTick` spins it up,
//! `FireAttachedGun` waits for `FullySpun`, a shot holds the trigger flag for 1.1 repeat delays.

use bevy_ecs::prelude::*;

use crate::base::flags::{RESERVED10, RESERVED11, RESERVED12};
use crate::deployable::ctx;
use crate::entity::invoke::{self, Invoke};
use crate::guns::magazine::weapon_fields;

const FULLY_SPUN: i32 = RESERVED10;
const SPINNING: i32 = RESERVED11;
const SHOOTING: i32 = RESERVED12;

/// `lastSpinToggleTime` (`Time.realtimeSinceStartup`, a float).
#[derive(Component, Debug, Clone, Copy)]
struct LastSpinToggle(f32);

fn spin_up_time(world: &World, w: Entity) -> Option<f32> {
    weapon_fields(world, w)?.spin_up_time
}

fn realtime(world: &World) -> f32 {
    super::realtime(world) as f32
}

/// `FlagsUpdateScope(SendNetworkUpdate)`: the flags, then one update if any changed.
fn set_flags(world: &mut World, w: Entity, flags: &[(i32, bool)]) {
    let mut changed = false;
    for &(f, on) in flags {
        changed |= ctx::set_local(world, w, f, on);
    }
    if changed {
        ctx::update(world, w);
    }
}

/// port: SpinUpWeapon.WarmupTick
#[crate::probe::hit]
pub fn warmup_tick(world: &mut World, w: Entity, wants_shoot: bool) {
    let Some(spin_up) = spin_up_time(world, w) else { return };
    let now = realtime(world);
    if wants_shoot {
        set_flags(world, w, &[(SPINNING, true)]);
        if invoke::due_at(world, w, Invoke::SetFullySpun).is_none() {
            invoke::schedule(world, w, Invoke::SetFullySpun, spin_up);
        }
        world.entity_mut(w).insert(LastSpinToggle(now));
    } else if now > world.get::<LastSpinToggle>(w).map_or(f32::NEG_INFINITY, |t| t.0) + 10.0 {
        invoke::cancel(world, w, Invoke::SetFullySpun);
        set_flags(world, w, &[(SPINNING, false), (FULLY_SPUN, false)]);
    }
}

/// port: SpinUpWeapon.CanShoot (every other gun can)
#[crate::probe::hit]
pub fn can_shoot(world: &World, w: Entity) -> bool {
    spin_up_time(world, w).is_none() || ctx::has(world, w, FULLY_SPUN)
}

/// port: SpinUpWeapon.OnAddedRemovedToTurret, for `e`'s attached gun (`UpdateUpdateAttachedWeapon`,
/// `SetIsOnline`, `OnDied`); the condition-loss invoke is the held gun's, not ported.
#[crate::probe::hit]
pub fn on_added_removed(world: &mut World, e: Entity, added: bool) {
    let Some(w) = super::brain(world, e).and_then(|b| b.weapon.weapon) else { return };
    notify(world, w, added);
}

/// port: SpinUpWeapon.OnAddedRemovedToTurret (a no-op on any other gun)
#[crate::probe::hit]
pub fn on_added_removed_to_turret(world: &mut World, w: Entity, added: bool) {
    notify(world, w, added);
}

pub(super) fn notify(world: &mut World, w: Entity, added: bool) {
    if world.get_entity(w).is_err() || spin_up_time(world, w).is_none() {
        return;
    }
    set_flags(world, w, &[(SPINNING, false), (FULLY_SPUN, false)]);
    if added {
        world.entity_mut(w).insert(LastSpinToggle(f32::NEG_INFINITY));
    } else {
        invoke::cancel(world, w, Invoke::SetFullySpun);
    }
}

/// port: SpinUpWeapon.ServerUse's trigger flag. Its `ServerIsReloading` skip never holds in a turret: the turret's reload isn't `ServerReload`.
#[crate::probe::hit]
pub fn on_server_use(world: &mut World, w: Entity, repeat_delay: f32) {
    if spin_up_time(world, w).is_none() {
        return;
    }
    set_flags(world, w, &[(SHOOTING, true)]);
    invoke::schedule(world, w, Invoke::StopMainTrigger, repeat_delay * 1.1);
}

/// port: SpinUpWeapon.SetFullySpun
#[crate::probe::hit]
pub fn set_fully_spun(world: &mut World, w: Entity) {
    set_flags(world, w, &[(FULLY_SPUN, true)]);
}

/// port: SpinUpWeapon.StopMainTrigger
#[crate::probe::hit]
pub fn stop_main_trigger(world: &mut World, w: Entity) {
    set_flags(world, w, &[(SHOOTING, false)]);
}

//! `FlameThrower` driven by an NPC: `ServerUse` (lights the flame, `StopFlameState` 1.25 s later),
//! `ServerReload`, `TopUpAmmo`. Reload times are `Time.time` (lockstep's clock).

use bevy_ecs::prelude::*;

use super::{FlameThrower, fields, flame_on, set_ammo, set_flame_state};
use crate::entity::held::owner_player;
use crate::entity::invoke::{Invoke, schedule};

/// `BaseEntity.Signal.Reload`.
const SIGNAL_RELOAD: i32 = 3;

/// port: FlameThrower.ServerIsReloading
#[crate::probe::hit]
pub(super) fn server_is_reloading(world: &World, w: Entity) -> bool {
    let now = crate::determinism::start::time(world);
    let (Some(s), Some(f)) = (world.get::<FlameThrower>(w), fields(world, w)) else { return false };
    now < s.last_reload_time + f.reload_duration
}

/// port: FlameThrower.ServerUse — only while the flame is off (`IsOnFire` is `IsFlameOn`'s flag);
/// the base `ServerUse` does nothing.
#[crate::probe::hit]
pub fn server_use(world: &mut World, w: Entity) {
    if flame_on(world, w) || server_is_reloading(world, w) {
        return;
    }
    set_flame_state(world, w, true);
    schedule(world, w, Invoke::StopFlameState, 1.25);
}

/// port: FlameThrower.StopFlameState
#[crate::probe::hit]
pub fn stop_flame_state(world: &mut World, w: Entity) {
    set_flame_state(world, w, false);
}

/// port: FlameThrower.ServerReload
#[crate::probe::hit]
pub fn server_reload(world: &mut World, w: Entity) {
    let Some(f) = fields(world, w) else { return };
    if server_is_reloading(world, w) {
        return;
    }
    set_flame_state(world, w, false);
    let now = crate::determinism::start::time(world);
    if let Some(mut s) = world.get_mut::<FlameThrower>(w) {
        s.last_reload_time = now;
    }
    let owner = owner_player(world, w);
    crate::entity::attack::start_attack_cooldown(world, w, owner, f.reload_duration);
    if let Some(p) = owner {
        crate::entity::rpc::signal_broadcast_no_arg(world, p, SIGNAL_RELOAD, 0);
    }
    set_ammo(world, w, f.max_ammo);
}

/// port: FlameThrower.TopUpAmmo
#[crate::probe::hit]
pub fn top_up_ammo(world: &mut World, w: Entity) {
    if let Some(f) = fields(world, w) {
        set_ammo(world, w, f.max_ammo);
    }
}

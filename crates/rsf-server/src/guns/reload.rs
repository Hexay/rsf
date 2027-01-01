//! Reloading: `StartReload` → (`ServerFractionalReloadInsert` …) → `Reload` and the reload
//! clock (`nextReloadTime`/`startReloadTime`, unscaled time). The ammo moves are `load`.

use bevy_ecs::prelude::*;

use super::ammo;
use super::load::{switch_ammo_types_if_needed, try_reload_magazine};
use super::magazine::{Magazine, weapon_fields};
use super::verify::{log, short_name, verify_client_rpc};
use crate::entity::NetworkDirty;
use crate::entity::attack::{calculate_cooldown_time, desync_clamped};
use crate::sim::SimTime;

/// `reloadStarted`, `reloadFinished`, `fractionalInsertCounter` and the reload clock.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ReloadState {
    pub next_reload_time: f32,
    pub start_reload_time: f32,
    pub started: bool,
    pub finished: bool,
    pub fractional_inserts: i32,
    /// `modsChangedInitialized`; when a free clock's DelayedModSetup is due (`guns::mods_changed`).
    pub mods_hooked: bool,
    pub mods_hook_at: f32,
    /// `CompoundBowWeapon.stringHoldTimeStart` (0: not held) and `movementPenalty` (`guns::compound_bow`).
    pub string_hold_time_start: f32,
    pub movement_penalty: f32,
}

impl Default for ReloadState {
    fn default() -> Self {
        Self {
            next_reload_time: f32::NEG_INFINITY,
            start_reload_time: f32::NEG_INFINITY,
            started: false,
            finished: false,
            fractional_inserts: 0,
            mods_hooked: false,
            mods_hook_at: f32::INFINITY,
            string_hold_time_start: 0.0,
            movement_penalty: 0.0,
        }
    }
}

fn state(world: &World, w: Entity) -> ReloadState {
    world.get::<ReloadState>(w).copied().unwrap_or_default()
}

fn set_state(world: &mut World, w: Entity, f: impl FnOnce(&mut ReloadState)) {
    let mut s = state(world, w);
    f(&mut s);
    world.entity_mut(w).insert(s);
}

fn now(world: &World) -> f32 {
    crate::sim::unscaled_time(world)
}

/// port: BaseProjectile.GetReloadCooldown
#[crate::probe::hit]
pub fn reload_cooldown(world: &World, w: Entity) -> f32 {
    (state(world, w).next_reload_time - now(world)).max(0.0)
}

/// port: BaseProjectile.HasReloadCooldown
#[crate::probe::hit]
pub fn has_reload_cooldown(world: &World, w: Entity) -> bool {
    now(world) < state(world, w).next_reload_time
}

fn reload_idle(world: &World, w: Entity) -> f32 {
    (now(world) - state(world, w).next_reload_time).max(0.0)
}

/// port: BaseProjectile.OnHeldChanged — the reload handshake restarts, the lights follow.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, w: Entity) {
    if world.get::<ReloadState>(w).is_some() {
        set_state(world, w, |s| {
            s.started = false;
            s.finished = false;
            s.fractional_inserts = 0;
        });
    }
    if weapon_fields(world, w).is_some() {
        crate::guns::attachments::update_attachments_state(world, w);
    }
    crate::autoturret::spin::on_held_changed(world, w);
    super::compound_bow::on_held_changed(world, w);
}

/// A failed `VerifyClientRPC`: `SendNetworkUpdate` and the handshake reset.
fn reject(world: &mut World, w: Entity) {
    world.entity_mut(w).insert(NetworkDirty);
    set_state(world, w, |s| {
        s.started = false;
        s.finished = false;
    });
}

/// port: BaseProjectile.GetReloadDuration
#[crate::probe::hit]
fn reload_duration(world: &World, player: Entity, w: Entity) -> f32 {
    let (Some(f), Some(m)) = (weapon_fields(world, w), world.get::<Magazine>(w)) else {
        return 0.0;
    };
    if !f.fractional_reload {
        return f.reload_time;
    }
    let n = (m.capacity - m.contents).min(ammo::available_ammo(
        world,
        player,
        m.ammo_types,
        m.ammo_type,
    ));
    f.reload_start_duration + f.reload_end_duration + f.reload_fraction_duration * n as f32
}

/// port: BaseProjectile.StartReload (guard `IsActiveItem`)
#[crate::probe::hit]
pub fn start_reload(world: &mut World, player: Entity, w: Entity) {
    if !verify_client_rpc(world, player, w) {
        return reject(world, w);
    }
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnWeaponReload, w, player) {
        return;
    }
    set_state(world, w, |s| {
        s.finished = false;
        s.started = true;
        s.fractional_inserts = 0;
    });
    if super::snowball_gun::can_refund_ammo(world, w) {
        switch_ammo_types_if_needed(world, player, w);
    }
    super::projectile_port::on_reload_started(world, w);
    let cooldown = reload_duration(world, player, w);
    let desync = desync_clamped(world, Some(player)).unwrap_or(0.1);
    let delta = world.resource::<SimTime>().slack_delta();
    let t = now(world);
    set_state(world, w, |s| {
        s.next_reload_time =
            calculate_cooldown_time(s.next_reload_time, cooldown, t, desync, delta);
        s.start_reload_time = s.next_reload_time - cooldown;
    });
}

/// port: BaseProjectile.Reload (guard `IsActiveItem`)
#[crate::probe::hit]
pub fn reload(world: &mut World, player: Entity, w: Entity) {
    if !verify_client_rpc(world, player, w) {
        return reject(world, w);
    }
    let name = short_name(world, w);
    let fractional = weapon_fields(world, w).is_some_and(|f| f.fractional_reload);
    let fail = |world: &mut World, why: String| {
        log("ReloadHack", &format!("{why} ({name})"));
        set_state(world, w, |s| {
            s.started = false;
            s.finished = false;
        });
    };
    if !state(world, w).started {
        return fail(world, "Request skipped".into());
    }
    if !fractional {
        let cd = reload_cooldown(world, w);
        if cd > 1.0 {
            return fail(world, format!("T-{cd}s"));
        }
        let idle = reload_idle(world, w);
        if idle > 1.5 {
            return fail(world, format!("T+{idle}s"));
        }
    }
    if fractional {
        set_state(world, w, |s| s.next_reload_time = f32::NEG_INFINITY);
        crate::entity::holster::update_shield_state(world, w, true);
    }
    set_state(world, w, |s| {
        s.started = false;
        s.finished = true;
    });
    if !fractional {
        try_reload_magazine(world, player, w, -1);
    }
}

/// port: BaseProjectile.ServerFractionalReloadInsert (guard `IsActiveItem`) — the vanilla
/// fall-through: "too early" resets the handshake but still reaches the rate test.
#[crate::probe::hit]
pub fn fractional_insert(world: &mut World, player: Entity, w: Entity) {
    if !verify_client_rpc(world, player, w) {
        return reject(world, w);
    }
    let name = short_name(world, w);
    let Some(f) = weapon_fields(world, w) else {
        return;
    };
    let reset = |world: &mut World| {
        set_state(world, w, |s| {
            s.started = false;
            s.finished = false;
        })
    };
    if !f.fractional_reload {
        return log(
            "ReloadHack",
            &format!("Fractional reload not allowed ({name})"),
        );
    }
    if !state(world, w).started {
        log(
            "ReloadHack",
            &format!("Fractional reload request skipped ({name})"),
        );
        return reset(world);
    }
    let idle = reload_idle(world, w);
    if idle > 3.0 {
        log("ReloadHack", &format!("T+{idle}s ({name})"));
        return reset(world);
    }
    let (t, s) = (now(world), state(world, w));
    if t < s.start_reload_time + f.reload_start_duration {
        log(
            "ReloadHack",
            &format!("Fractional reload too early ({name})"),
        );
        reset(world);
    }
    let due = s.start_reload_time
        + f.reload_start_duration
        + s.fractional_inserts as f32 * f.reload_fraction_duration;
    if t < due {
        log(
            "ReloadHack",
            &format!("Fractional reload rate too high ({name})"),
        );
        return reset(world);
    }
    set_state(world, w, |s| s.fractional_inserts += 1);
    if world
        .get::<Magazine>(w)
        .is_some_and(|m| m.contents < m.capacity)
    {
        try_reload_magazine(world, player, w, 1);
    }
}

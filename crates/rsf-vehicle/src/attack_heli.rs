//! `AttackHelicopter` over [`crate::heli`]: lights with the engine, the pilot's rocket and flare
//! triggers (launches through `Env::try_fire_attack_rocket` / `try_fire_attack_flare`: the
//! server's `engine/rockets.rs`), the gunner view flag and the gunner's input (the turret's
//! `InputTick` through `Env::turret_input_tick`: the server's `engine/turret*.rs`).

use crate::engine::{self, EngineState};
use crate::env::{Env, traced};
use crate::input::{InputState, button};
use crate::Vehicle;

/// `Flags.Reserved5`: the lights, on while the engine is starting or on.
pub const RESERVED5: i32 = 0x800;
/// `IN_GUNNER_VIEW_FLAG`
pub const RESERVED9: i32 = 0x2_0000;

/// The attack helicopter's own fields (`Heli::attack`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Attack {
    /// `timeSinceFailedWeaponFireRPC` / `timeSinceFailedFlareRPC` zero times.
    pub failed_weapon_rpc: f32,
    pub failed_flare_rpc: f32,
    /// `timeSinceLastGunnerInput`'s zero time.
    pub last_gunner_input: f32,
}

/// port: AttackHelicopter.OnFlagsChanged — after PlayerHelicopter's: on an engine state change,
/// `Reserved5` = starting or on. The turret's `OnAddedRemovedToTurret` is the engine's.
pub fn on_flags_changed(env: &mut dyn Env, v: &mut Vehicle, old: i32) {
    traced(env, "AttackHelicopter.OnFlagsChanged", Some(v.id), &[], |env| {
        crate::heli::on_flags_changed(env, v);
        let cur = engine::state(v);
        if cur == engine::state_from(&v.engine, old) {
            return;
        }
        if cur == EngineState::Off { env.set_flags(v, 0, RESERVED5) } else { env.set_flags(v, RESERVED5, 0) }
    })
}

/// port: AttackHelicopter.PilotInput — after PlayerHelicopter's, with the engine on: FIRE_PRIMARY
/// held fires a rocket (a fresh press that can't: `WeaponFireFailed`), a FIRE_SECONDARY press a
/// flare (`FlareFireFailed`).
pub fn pilot_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    if v.flags & crate::flags::ON == 0 {
        return;
    }
    if input.is_down(button::FIRE_PRIMARY) {
        if env.try_fire_attack_rocket(v.id, player) {
            env.mark_all_mounted_hostile(v.id);
        } else if input.just_pressed(button::FIRE_PRIMARY) {
            let ammo = env.attack_rocket_amount(v.id);
            weapon_fire_failed(env, v, ammo, player);
        }
    }
    if input.just_pressed(button::FIRE_SECONDARY) && !env.try_fire_attack_flare(v.id) {
        failed_rpc(env, v, "FlareFireFailed", player, |a| &mut a.failed_flare_rpc);
    }
}

/// port: AttackHelicopter.WeaponFireFailed
fn weapon_fire_failed(env: &mut dyn Env, v: &mut Vehicle, ammo: i32, player: u64) {
    if ammo <= 0 {
        failed_rpc(env, v, "WeaponFireFailed", player, |a| &mut a.failed_weapon_rpc);
    }
}

/// port: AttackHelicopter.FlareFireFailed — at most one RPC a second (`zero`: its `TimeSince`).
fn failed_rpc(env: &mut dyn Env, v: &mut Vehicle, name: &'static str, player: u64, zero: fn(&mut Attack) -> &mut f32) {
    let now = env.time();
    let Some(t) = v.heli.attack.as_mut().map(zero) else { return };
    if now - *t > 1.0 {
        *t = now;
        env.client_rpc_player(v.id, name, player);
    }
}

/// port: AttackHelicopter.PassengerInput — the gunner's input time; with the engine on and the
/// gunner view open the turret's `InputTick` (a fresh FIRE_PRIMARY that fired nothing:
/// `WeaponFireFailed` on the turret's inventory ammo), then the pod's (FIRE_SECONDARY held fires a
/// rocket; a fresh press that can't: `WeaponFireFailed`). Not ported: a view-closed gunner's
/// `WarmupTick(false)` on a spin-up gun.
pub fn passenger_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    let now = env.time();
    if let Some(a) = v.heli.attack.as_mut() {
        a.last_gunner_input = now;
    }
    if v.flags & crate::flags::ON == 0 || v.flags & RESERVED9 == 0 {
        return;
    }
    let (fire1, fire2, reload) = (input.is_down(button::FIRE_PRIMARY), input.is_down(button::FIRE_SECONDARY), input.is_down(button::RELOAD));
    if env.turret_input_tick(v.id, fire1, reload, player) {
        env.mark_all_mounted_hostile(v.id);
    } else if input.just_pressed(button::FIRE_PRIMARY) {
        let ammo = env.turret_inventory_ammo(v.id);
        weapon_fire_failed(env, v, ammo, player);
    }
    if fire2 && env.try_fire_attack_rocket(v.id, player) {
        env.mark_all_mounted_hostile(v.id);
    } else if input.just_pressed(button::FIRE_SECONDARY) {
        let ammo = env.attack_rocket_amount(v.id);
        weapon_fire_failed(env, v, ammo, player);
    }
}

/// port: AttackHelicopter.RPC_OpenGunnerView — a passenger, the engine on
/// and outside a safe zone to open (`CanBeLooted` is the caller's).
/// port: AttackHelicopter.RPC_CloseGunnerView
pub fn set_gunner_view(env: &mut dyn Env, v: &mut Vehicle, open: bool, passenger: bool, in_safe_zone: bool) {
    if !passenger || (open && (v.flags & crate::flags::ON == 0 || in_safe_zone)) {
        return;
    }
    if open { env.set_flags(v, RESERVED9, 0) } else { env.set_flags(v, 0, RESERVED9) }
}

/// port: AttackHelicopter.PrePlayerDismount — a passenger leaving closes the gunner view.
pub fn pre_player_dismount(env: &mut dyn Env, v: &mut Vehicle, passenger: bool) {
    if passenger && v.flags & RESERVED9 != 0 {
        env.set_flags(v, 0, RESERVED9);
    }
}

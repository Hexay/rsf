//! `PlayerBoatLock` over a steering wheel's record (`steeringWheel.lockCode`, never sent: `entity::save_secrets`);
//! `wrongCodes` and `lastWrongTime`, not saved, on its `Placed`.

use bevy_ecs::prelude::*;
use rsf_physics::v3;

use super::{Timer, ctx};
use crate::base::code_lock::{BLOCK_WARNING, LOCKOUT_COOLDOWN, MAX_FAILED_ATTEMPTS, is_numeric, shock};
use crate::base::flags::RESERVED10;
use crate::building::Placed;
use crate::entity::player::{Player, life};
use crate::entity::saved::Restored;
use crate::privilege::cache_port::simple_privilege_is_authed;
use crate::privilege::vehicle_privilege::{add_player, of_wheel};
use crate::truth::boat_fields::WheelFields;

pub fn code(world: &World, wheel: Entity) -> &str {
    world.get::<Restored>(wheel).and_then(|r| r.0.steering_wheel.as_deref()?.lock_code.as_deref()).unwrap_or("")
}

pub fn has_a_lock(world: &World, wheel: Entity) -> bool {
    !code(world, wheel).is_empty()
}

/// port: PlayerBoatLock.DoEffect
#[crate::probe::hit]
fn do_effect(world: &mut World, wheel: Entity, which: fn(&WheelFields) -> &String) {
    let path = ctx::prefab(world, wheel).and_then(|p| p.fields.base.wheel.as_ref()).map(|f| which(f).clone());
    let at = ctx::field_point(world, wheel, "EffectLocation").unwrap_or_default();
    crate::combat::effects::run_on(world, &path.unwrap_or_default(), wheel, 0, at, v3(0.0, 0.0, 1.0), 0, 0);
}

/// port: PlayerBoatLock.HasLockPermission
#[crate::probe::hit]
pub fn has_lock_permission(world: &World, wheel: Entity, player: Entity) -> bool {
    if world.get::<Player>(player).is_none_or(|p| p.lifestate == life::DEAD) {
        return false;
    }
    !has_a_lock(world, wheel) || of_wheel(world, wheel).is_some_and(|p| simple_privilege_is_authed(world, p, player))
}

/// port: PlayerBoatLock.CodeEntryBlocked — without a lock every code is refused.
#[crate::probe::hit]
fn code_entry_blocked(world: &World, wheel: Entity, player: Entity) -> bool {
    !has_a_lock(world, wheel) || (!has_lock_permission(world, wheel, player) && ctx::has(world, wheel, RESERVED10))
}

/// port: PlayerBoatLock.TrySetNewCode
#[crate::probe::port(ent = None)]
fn try_set_new_code(world: &mut World, wheel: Entity, code: &str, player: Entity) -> bool {
    if code.encode_utf16().count() != 4 || !is_numeric(code) {
        return false;
    }
    if let Some(mut r) = world.get_mut::<Restored>(wheel) {
        r.0.steering_wheel.get_or_insert_with(Default::default).lock_code = Some(code.to_owned());
    }
    if let Some(p) = of_wheel(world, wheel) {
        add_player(world, p, ctx::userid(world, player));
    }
    ctx::update(world, wheel);
    true
}

/// port: PlayerBoatLock.TryAddALock
#[crate::probe::hit]
pub fn try_add_a_lock(world: &mut World, wheel: Entity, code: &str, player: Entity) {
    if !crate::combat::state::is_dead(world, wheel) && try_set_new_code(world, wheel, code, player) {
        do_effect(world, wheel, |f| &f.locked);
    }
}

/// port: PlayerBoatLock.TryChangeCode
#[crate::probe::hit]
pub fn try_change_code(world: &mut World, wheel: Entity, code: &str, player: Entity) {
    if has_a_lock(world, wheel) && !crate::combat::state::is_dead(world, wheel) && try_set_new_code(world, wheel, code, player) {
        do_effect(world, wheel, |f| &f.code_changed);
    }
}

/// port: PlayerBoatLock.TryOpenWithCode — a wrong code shocks `(wrongCodes + 1) × 5`, warns past 5 and blocks entry at
/// `codelock.maxfailedattempts` for `codelock.lockoutcooldown` s.
#[crate::probe::port(ent = None)]
pub fn try_open_with_code(world: &mut World, wheel: Entity, player: Entity, entered: &str) -> bool {
    if code_entry_blocked(world, wheel, player) {
        return false;
    }
    if entered == code(world, wheel) {
        do_effect(world, wheel, |f| &f.unlocked);
        set_wrong(world, wheel, 0, None);
        ctx::update(world, wheel);
        return true;
    }
    let now = crate::sim::realtime(world);
    let (count, last) = world.get::<Placed>(wheel).map_or((0, None), |p| (p.boat.wrong_codes, p.boat.last_wrong_time));
    let count = if last.is_none_or(|t| now > t + 60.0) { 0 } else { count };
    do_effect(world, wheel, |f| &f.denied);
    do_effect(world, wheel, |f| &f.shock);
    shock(world, player, wheel, (count + 1) as f32 * 5.0);
    let count = count + 1;
    if count > 5 {
        crate::base::toast(world, player, 1, BLOCK_WARNING);
    }
    if count as f32 >= MAX_FAILED_ATTEMPTS {
        ctx::set(world, wheel, RESERVED10, true);
        ctx::invoke(world, wheel, Timer::WheelClearCodeEntryBlocked, LOCKOUT_COOLDOWN);
    }
    set_wrong(world, wheel, count, Some(now));
    false
}

/// `wrongCodes = count`, with `lastWrongTime` when given.
fn set_wrong(world: &mut World, wheel: Entity, count: i32, at: Option<f32>) {
    if let Some(mut p) = world.get_mut::<Placed>(wheel) {
        p.boat.wrong_codes = count;
        p.boat.last_wrong_time = at.or(p.boat.last_wrong_time);
    }
}

/// port: PlayerBoatLock.ClearCodeEntryBlocked
#[crate::probe::hit]
pub fn clear_code_entry_blocked(world: &mut World, wheel: Entity) {
    ctx::set(world, wheel, RESERVED10, false);
    set_wrong(world, wheel, 0, None);
}

/// port: PlayerBoatLock.PostServerLoad
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, wheel: Entity) {
    ctx::set(world, wheel, RESERVED10, false);
}

//! `ModularCarCodeLock` over a car's record: `lockCode` in its disk part (`DiskOnly`), `hasLock` and
//! `whitelistUsers` in the networked one; `wrongCodes` and `lastWrongTime` (not saved) on its engine.
//! The RPCs that reach it are `vehicle::keycode`'s.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, ModularCar};

use crate::base::flags::{self, RESERVED10};
use crate::entity::NetworkDirty;
use crate::entity::invoke::Invoke;
use crate::entity::player::{Player, life};
use crate::entity::saved::Restored;
use crate::persist::disk::DiskOnly;
use crate::vehicle::engine::{Engine, car::check_enable_central_locking};

pub const CLEAR_CODE_ENTRY_BLOCKED: &str = "ModularCarCodeLock.ClearCodeEntryBlocked";
/// `ModularCarCodeLock.LOCK_DESTROY_HEALTH`
const LOCK_DESTROY_HEALTH: f32 = 0.2;

pub(super) fn code(world: &World, car: Entity) -> &str {
    world.get::<DiskOnly>(car).and_then(|d| d.0.modular_car.as_deref()?.lock_code.as_deref()).unwrap_or("")
}

/// `ModularCar.IsLockable`: `CarLock.HasALock`.
pub fn has_a_lock(world: &World, car: Entity) -> bool {
    rsf_vehicle::ground_parts::code_lock_has_a_lock(code(world, car))
}

/// `Code = text`; the networked `hasLock` follows it.
pub(super) fn set_code(world: &mut World, car: Entity, text: String) {
    let has = !text.is_empty();
    if world.get::<DiskOnly>(car).is_none() {
        world.entity_mut(car).insert(DiskOnly(Box::<ProtoEntity>::default()));
    }
    if let Some(mut d) = world.get_mut::<DiskOnly>(car) {
        d.0.modular_car.get_or_insert_with(Box::default).lock_code = Some(text);
    }
    with_networked(world, car, |m| m.has_lock = has);
}

pub(super) fn with_networked<R>(world: &mut World, car: Entity, f: impl FnOnce(&mut ModularCar) -> R) -> Option<R> {
    let r = world.get_mut::<Restored>(car)?;
    Some(f(r.into_inner().0.modular_car.get_or_insert_with(Box::default)))
}

/// port: ModularCarCodeLock.PlayerCanUseThis — a door with central locking off is free.
#[crate::probe::hit]
pub fn player_can_use(world: &World, car: Entity, player: Entity, door: bool) -> bool {
    if door && !rsf_vehicle::modular::central_locking_is_on(Some(flags::get(world, car))) {
        return true;
    }
    has_lock_permission(world, car, player)
}

/// port: ModularCarCodeLock.ToggleCentralLocking
#[crate::probe::hit]
pub fn toggle_central_locking(world: &mut World, car: Entity) {
    let on = rsf_vehicle::modular::central_locking_is_on(Some(flags::get(world, car)));
    flags::set(world, car, flags::RESERVED2, !on);
}

/// A `ModularCarSeat`'s `associatedSeatingModule` (its parent) and that module's `DoorsAreLockable`.
fn seating_module(world: &World, seat: Entity) -> Option<(Entity, bool)> {
    if !crate::vehicle::prefab(world, seat).is_some_and(|i| i.is("ModularCarSeat")) {
        return None;
    }
    let module = crate::children::parent_of(world, seat)?;
    let lockable = crate::vehicle::prefab(world, module).and_then(|i| i.fields.base.modular.as_ref()).is_some_and(|m| m.doors_lockable);
    Some((module, lockable))
}

/// The `ModularCar` a module sits on.
pub fn car_of_module(world: &World, module: Entity) -> Option<Entity> {
    crate::children::parent_of(world, module).filter(|&c| crate::vehicle::prefab(world, c).is_some_and(|i| i.is("ModularCar")))
}

/// port: ModularCarSeat.CanSwapToThis — a lockable seating module on a `ModularCar` asks the car
/// (`PlayerCanUseThis`, Door); any other mountable allows.
#[crate::probe::hit]
pub fn can_swap_to(world: &World, seat: Entity, player: Entity) -> bool {
    let Some((module, true)) = seating_module(world, seat) else { return true };
    car_of_module(world, module).is_none_or(|car| player_can_use(world, car, player, true))
}

/// `ModularCar.MountEligable`'s own part (`base_vehicle::owner`).
pub fn mount_eligible(world: &World, car: Entity, ideal: Option<Entity>, player: Entity) -> bool {
    ideal.and_then(|s| seating_module(world, s)).is_some_and(|(_, lockable)| !lockable) || player_can_use(world, car, player, true)
}

/// port: ModularCarCodeLock.HasLockPermission(BasePlayer) — alive, then no lock or whitelisted.
#[crate::probe::hit]
pub fn has_lock_permission(world: &World, car: Entity, player: Entity) -> bool {
    let Some(p) = world.get::<Player>(player).filter(|p| p.lifestate != life::DEAD) else { return false };
    !has_a_lock(world, car)
        || world.get::<Restored>(car).and_then(|r| r.0.modular_car.as_deref()).is_some_and(|m| m.whitelist_users.contains(&p.userid))
}

/// port: ModularCarCodeLock.TryAddPlayer
#[crate::probe::port(ent = None, user = None)]
pub fn try_add_player(world: &mut World, car: Entity, userid: u64) -> bool {
    with_networked(world, car, |m| {
        let new = !m.whitelist_users.contains(&userid);
        if new {
            m.whitelist_users.push(userid);
        }
        new
    }) == Some(true)
}

/// port: ModularCarCodeLock.TryRemovePlayer
#[crate::probe::port(ent = None, user = None)]
pub fn try_remove_player(world: &mut World, car: Entity, userid: u64) -> bool {
    let remove = |m: &mut ModularCar| m.whitelist_users.iter().position(|&u| u == userid).map(|i| m.whitelist_users.remove(i));
    with_networked(world, car, remove).flatten().is_some()
}

/// port: ModularCarCodeLock.CodeEntryBlocked — without a lock every code is refused.
#[crate::probe::hit]
fn code_entry_blocked(world: &World, car: Entity, player: Entity) -> bool {
    !has_a_lock(world, car) || (!has_lock_permission(world, car, player) && flags::has(world, car, RESERVED10))
}

/// port: ModularCarCodeLock.TrySetNewCode
#[crate::probe::port(ent = None, user = None)]
pub fn try_set_new_code(world: &mut World, car: Entity, code: &str, userid: u64) -> bool {
    if code.encode_utf16().count() != 4 || !crate::base::code_lock::is_numeric(code) {
        return false;
    }
    set_code(world, car, code.to_owned());
    with_networked(world, car, |m| m.whitelist_users = vec![userid]);
    world.entity_mut(car).insert(NetworkDirty);
    true
}

/// port: ModularCarCodeLock.TryAddALock — answers `HasALock`, whatever the code.
#[crate::probe::port(ent = None, user = None)]
pub fn try_add_a_lock(world: &mut World, car: Entity, code: &str, userid: u64) -> bool {
    if crate::combat::state::is_dead(world, car) {
        return false;
    }
    try_set_new_code(world, car, code, userid);
    has_a_lock(world, car)
}

/// port: ModularCarCodeLock.RemoveLock — the whitelist stays.
#[crate::probe::port(ent = None, user = None)]
pub fn remove_lock(world: &mut World, car: Entity) {
    if has_a_lock(world, car) {
        set_code(world, car, String::new());
        world.entity_mut(car).insert(NetworkDirty);
    }
}

/// port: ModularCarCodeLock.TryOpenWithCode — a wrong code shocks `(wrongCodes + 1) × 5`, warns past 5 and
/// blocks entry at `codelock.maxfailedattempts` for `codelock.lockoutcooldown` s; the right one whitelists.
#[crate::probe::hit]
pub fn try_open_with_code(world: &mut World, car: Entity, player: Entity, entered: &str) -> bool {
    use crate::base::code_lock::{BLOCK_WARNING, LOCKOUT_COOLDOWN, MAX_FAILED_ATTEMPTS, shock};
    if code_entry_blocked(world, car, player) {
        return false;
    }
    if entered != code(world, car) {
        let now = crate::sim::realtime(world);
        let (last, count) = world.get::<Engine>(car).map_or((None, 0), |e| (e.0.car.last_wrong_time, e.0.car.wrong_codes));
        let count = if last.is_none_or(|t| now > t + 60.0) { 0 } else { count };
        shock(world, player, car, (count + 1) as f32 * 5.0);
        let count = count + 1;
        if count > 5 {
            crate::base::toast(world, player, 1, BLOCK_WARNING);
        }
        if count as f32 >= MAX_FAILED_ATTEMPTS {
            flags::set(world, car, RESERVED10, true);
            crate::entity::invoke_lockstep::invoke(world, car, Invoke::CarCodeEntryUnblock, LOCKOUT_COOLDOWN);
        }
        set_wrong(world, car, count, Some(now));
        return false;
    }
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else { return false };
    let added = with_networked(world, car, |m| {
        let new = !m.whitelist_users.contains(&userid);
        if new {
            m.whitelist_users.push(userid);
        }
        new
    });
    if added == Some(true) {
        set_wrong(world, car, 0, None);
    }
    world.entity_mut(car).insert(NetworkDirty);
    true
}

/// `wrongCodes = count`, with `lastWrongTime` when given.
fn set_wrong(world: &mut World, car: Entity, count: i32, at: Option<f32>) {
    if let Some(mut e) = world.get_mut::<Engine>(car) {
        e.0.car.wrong_codes = count;
        if at.is_some() {
            e.0.car.last_wrong_time = at;
        }
    }
}

/// port: ModularCarCodeLock.ClearCodeEntryBlocked
#[crate::probe::hit]
pub fn clear_code_entry_blocked(world: &mut World, car: Entity) {
    flags::set(world, car, RESERVED10, false);
    set_wrong(world, car, 0, None);
}

/// port: ModularCar.PostServerLoad — `CarLock.PostServerLoad`: a lockout ends with a restart (its invoke is
/// not saved). A dead car's `Kill` is not ported here.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, car: Entity) {
    if crate::vehicle::prefab(world, car).is_some_and(|i| i.is("ModularCar")) {
        flags::set(world, car, RESERVED10, false);
        check_enable_central_locking(world, car);
    }
}

/// port: VehicleModuleSeating.PlayerCanDestroyLock — a driver's module at a fifth of its health or less; a
/// mounted player only without the lock's permission.
#[crate::probe::hit]
pub fn player_can_destroy_lock(world: &mut World, module: Entity, car: Entity, player: Entity) -> bool {
    if crate::combat::state::is_dead(world, car) {
        return false;
    }
    let seats = crate::vehicle::seats_of(world, module);
    seats.iter().any(|&s| crate::vehicle::is_driver_seat(world, module, s))
        && has_a_lock(world, car)
        && crate::combat::health_port::health_fraction(world, module) <= LOCK_DESTROY_HEALTH
        && !(world.get::<crate::vehicle::Mounted>(player).is_some() && has_lock_permission(world, car, player))
}

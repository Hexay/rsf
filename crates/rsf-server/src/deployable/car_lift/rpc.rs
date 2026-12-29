//! ModularCarGarage's RPCs; distance, sight and rate are `rpc_surface`'s guards, as declared.

use bevy_ecs::prelude::*;
use rsf_io::garage;
use rsf_physics::Vec3;

use super::loot::{self, car_on, refresh_lift_state};
use super::{CarLift, host::with_lift};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::vehicle::attached_modules::attached;
use crate::vehicle::modular_car::{edit, lock};

type Handler = fn(&mut World, &Rpc) -> Result<(), RpcError>;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "ModularCarGarage.RPC_RepairItem" => repair_item,
        "ModularCarGarage.RPC_OpenEditing" => open_editing,
        "ModularCarGarage.RPC_DiedWithKeypadOpen" => died_with_keypad_open,
        "ModularCarGarage.RPC_SelectedLootItem" => |w, r| {
            let uid = r.read().u64().or_kick(r)?;
            loot::selected(w, r.player, r.target, uid);
            Ok(())
        },
        "ModularCarGarage.RPC_DeselectedLootItem" => |w, r| {
            loot::deselected(w, r.player, r.target);
            Ok(())
        },
        "ModularCarGarage.RPC_StartKeycodeEntry" => |w, r| {
            loot::set_entering_keycode(w, r.target, true);
            Ok(())
        },
        "ModularCarGarage.RPC_RequestAddLock" => request_add_lock,
        "ModularCarGarage.RPC_RequestRemoveLock" => request_remove_lock,
        "ModularCarGarage.RPC_RequestNewCode" => request_new_code,
        "ModularCarGarage.RPC_StartDestroyingChassis" => start_destroying_chassis,
        "ModularCarGarage.RPC_StopDestroyingChassis" => stop_destroying_chassis,
        "ModularCarGarage.Server_RequestFuelExtract" => request_fuel_extract,
        _ => return None,
    })
}

/// `Effect.server.Run(<field>.resourcePath, this, 0, zero, zero)`.
fn effect(world: &mut World, lift: Entity, field: &str) {
    if let Some(path) = ctx::prefab(world, lift).and_then(|p| p.io.as_ref()?.get(field)?.as_str().map(str::to_owned)) {
        crate::combat::effects::run_on(world, &path, lift, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
}

/// port: ModularCarGarage.RPC_RepairItem
#[crate::probe::hit]
fn repair_item(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let uid = rpc.read().u64().or_kick(rpc)?;
    let Some(car) = car_on(world, rpc.target) else { return Ok(()) };
    match edit::get_vehicle_item(world, car, uid) {
        Some(item) if edit::is_chassis(world, &item) || edit::module_prefab(world, &item).is_some() => {
            if crate::combat::repair::pay_item_repair(world, rpc.player, &item) {
                edit::repaired(world, car, uid);
                loot::mark_editors(world, car);
                crate::combat::effects::run_on(world, "assets/bundled/prefabs/fx/repairbench/itemrepair.prefab", rpc.target, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
            }
            effect(world, rpc.target, "repairEffect");
        }
        Some(_) => rpc.reject("not a car part"),
        None => rpc.reject("no such item"),
    }
    Ok(())
}

/// port: ModularCarGarage.RPC_OpenEditing — not while the platform moves (`vehicleLiftAnim.isPlaying`).
#[crate::probe::hit]
fn open_editing(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let lift = world.get::<CarLift>(rpc.target).map(|l| (l.anim, l.garage.vehicle_lift_state));
    if lift.is_some_and(|(anim, _)| !anim.playing) {
        if !loot::player_open_loot(world, rpc.player, rpc.target) {
            rpc.reject("PlayerOpenLoot");
        }
    } else {
        tracing::debug!(target: "rsf_server::validate", "RPC_OpenEditing: the lift moves {lift:?}");
    }
    Ok(())
}

/// port: ModularCarGarage.RPC_DiedWithKeypadOpen
#[crate::probe::hit]
fn died_with_keypad_open(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    loot::set_entering_keycode(world, rpc.target, false);
    if let Some(mut l) = world.get_mut::<CarLift>(rpc.target) {
        l.looting.clear();
    }
    refresh_lift_state(world, rpc.target);
    Ok(())
}

/// `lockResourceCost`: (item, amount).
fn lock_cost(world: &World, lift: Entity) -> Option<(i32, f32)> {
    let cost = ctx::prefab(world, lift)?.io.as_ref()?.get("lockResourceCost")?.clone();
    let name = cost.get("itemDef")?.as_str()?.trim_start_matches("item:").to_owned();
    let item = world.resource::<crate::truth::ItemDefinitions>().by_name(&name)?.itemid;
    Some((item, cost.get("amount")?.as_f64()? as f32))
}

/// port: ModularCarGarage.RPC_RequestAddLock
#[crate::probe::hit]
fn request_add_lock(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(car) = car_on(world, rpc.target).filter(|&c| !lock::has_a_lock(world, c)) else { return Ok(()) };
    let code = rpc.read().game_string(256).or_kick(rpc)?;
    let Some((item, amount)) = lock_cost(world, rpc.target) else { return Ok(()) };
    let user = ctx::userid(world, rpc.player);
    if crate::building::pay::get_amount(world, rpc.player, item) as f32 >= amount && lock::try_add_a_lock(world, car, &code, user) {
        crate::building::pay::take(world, rpc.player, item, crate::math::mathf::ceil_to_int(amount));
        effect(world, rpc.target, "addRemoveLockEffect");
    }
    Ok(())
}

/// port: ModularCarGarage.RPC_RequestRemoveLock
#[crate::probe::hit]
fn request_remove_lock(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(car) = car_on(world, rpc.target).filter(|&c| lock::has_a_lock(world, c)) {
        lock::remove_lock(world, car);
        effect(world, rpc.target, "addRemoveLockEffect");
    }
    Ok(())
}

/// port: ModularCarGarage.RPC_RequestNewCode
#[crate::probe::hit]
fn request_new_code(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(car) = car_on(world, rpc.target).filter(|&c| lock::has_a_lock(world, c)) else { return Ok(()) };
    let code = rpc.read().game_string(256).or_kick(rpc)?;
    let user = ctx::userid(world, rpc.player);
    if lock::try_set_new_code(world, car, &code, user) {
        effect(world, rpc.target, "changeLockCodeEffect");
    }
    Ok(())
}

/// port: ModularCarGarage.RPC_StartDestroyingChassis — without a car vanilla throws (`carOccupant.HasAnyModules`).
#[crate::probe::hit]
fn start_destroying_chassis(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let car = loot::car_occupant(world, rpc.target).ok_or_else(|| rpc.err())?;
    if attached(world, car).is_empty() {
        with_lift(world, rpc.target, |io, _, id, _| garage::start_destroying_chassis(io, id));
    }
    Ok(())
}

/// port: ModularCarGarage.RPC_StopDestroyingChassis
#[crate::probe::hit]
fn stop_destroying_chassis(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    with_lift(world, rpc.target, |io, _, id, _| garage::stop_chassis_destroy(io, id));
    Ok(())
}

/// port: ModularCarGarage.FinishDestroyingChassis — with modules on the car, or no car, the flag stays set.
#[crate::probe::hit]
pub fn finish_destroying_chassis(world: &mut World, lift: Entity) {
    let Some(car) = car_on(world, lift).filter(|&c| attached(world, c).is_empty()) else { return };
    crate::entity::kill::kill_mode(world, car, rsf_net::DestroyMode::GIB);
    with_lift(world, lift, |io, _, id, _| garage::set_destroying_chassis(io, id, false));
}

/// port: ModularCarGarage.Server_RequestFuelExtract — each crude tank module's slot 0, a stack at most, to a looter.
#[crate::probe::hit]
fn request_fuel_extract(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !world.get::<CarLift>(rpc.target).is_some_and(|l| l.looting.contains(&rpc.player)) {
        return Ok(());
    }
    let car = loot::car_occupant(world, rpc.target).ok_or_else(|| rpc.err())?;
    for module in attached(world, car) {
        let tank = crate::children::children_of(world, module).into_iter().find(|&k| ctx::is(world, k, "LiquidContainerCrude"));
        let Some(tank) = tank else { continue };
        if let Some(item) = crate::loot::component_take::take_stack(world, tank) {
            crate::io::liquid::sync(world, tank);
            crate::gather::give::give_item(world, rpc.player, item, crate::gather::give::GiveReason::Generic);
        }
    }
    Ok(())
}

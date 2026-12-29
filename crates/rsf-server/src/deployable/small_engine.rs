//! A player boat's `SmallEngine`: its switch, its reverse and its fuel tank (SmallEngine.cs:220-334). What the boat's
//! motion reads: the flags `ON` and [`IN_REVERSE`], and [`try_use_fuel`]; the fuel's state is in `Placed::boat`.
//! TODO(exact): `OnPickedUp` (the tank's fuel to the player), `AdminFixUp`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::ctx::{self, Rpc};
use super::Handler;
use crate::base::flags::{ON, RESERVED3, RESERVED4};
use crate::building::Placed;
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::rpc_server::RpcError;
use crate::loot::LootInventory;
use crate::privilege::player_boat::is_player_authed_on_child_entity;
use crate::vehicle::loot::{fuel_storage, fuel_storage_id};

pub const CLASS: &str = "SmallEngine";
pub const IN_REVERSE: i32 = RESERVED3;
const HAS_FUEL: i32 = RESERVED4;
const HAS_FUEL_SITE: &str = "EntityFuelSystem.HasFuel";
/// The tap's site around a player boat's fixed step: its speed limit's, its engines' fuel checks' and its drag's draws, in
/// that order (RandTap.cs).
pub const BOAT_STEP_SITE: &str = "PlayerBoat.VehicleFixedUpdate";
/// `EntityFuelSystem.IsInFuelInteractionRange`, server side.
const FUEL_RANGE: f32 = 3.0;

pub fn handler(key: &str) -> Option<Handler> {
    match key {
        "SmallEngine.TurnOn" => Some(turn_on),
        "SmallEngine.TurnOff" => Some(turn_off),
        "SmallEngine.SV_ToggleReverse" => Some(toggle_reverse),
        "SmallEngine.RPC_OpenFuel" => Some(open_fuel),
        _ => None,
    }
}

/// port: SmallEngine.TurnOn(RPCMessage) — guards IsVisible(3), CallsPerSecond(5); with TurnOn().
#[crate::probe::hit]
fn turn_on(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if has_fuel(world, rpc.target) && authed(world, rpc) {
        ctx::set(world, rpc.target, ON, true);
    }
    Ok(())
}

/// port: SmallEngine.TurnOff(RPCMessage) — guards IsVisible(3), CallsPerSecond(5); with TurnOff().
#[crate::probe::hit]
fn turn_off(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if authed(world, rpc) {
        ctx::set(world, rpc.target, ON, false);
    }
    Ok(())
}

/// port: SmallEngine.SV_ToggleReverse (guards IsVisible(3), CallsPerSecond(5)).
#[crate::probe::hit]
fn toggle_reverse(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if authed(world, rpc) && super::sail::is_child_of_interactable_player_boat(world, rpc.target) {
        let on = !ctx::has(world, rpc.target, IN_REVERSE);
        ctx::set(world, rpc.target, IN_REVERSE, on);
    }
    Ok(())
}

/// port: SmallEngine.RPC_OpenFuel (guard IsVisible(3)) — with EntityFuelSystem.LootFuel.
#[crate::probe::hit]
fn open_fuel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !authed(world, rpc) {
        return Ok(());
    }
    let Some(tank) = fuel_storage(world, rpc.target) else { return Ok(()) };
    if distance(world, tank, eyes_position(world, rpc.player)) <= FUEL_RANGE {
        crate::loot::panel::player_open_loot(world, rpc.player, tank);
    }
    Ok(())
}

fn authed(world: &mut World, rpc: &Rpc) -> bool {
    is_player_authed_on_child_entity(world, rpc.target, rpc.player, true)
}

/// `fuelSystem.HasFuel()` in a call of its own.
pub fn has_fuel(world: &mut World, engine: Entity) -> bool {
    let now = crate::determinism::start::time(world);
    has_fuel_in(world, engine, HAS_FUEL_SITE, now)
}

/// `EntityFuelSystem.HasFuel`: looked at again 1 to 2 s after the last time; `site`: the call the tap records its draw in.
fn has_fuel_in(world: &mut World, engine: Entity, site: &str, now: f32) -> bool {
    let Some(state) = world.get::<Placed>(engine).map(|p| p.boat) else { return false };
    if now <= state.next_fuel_check {
        return state.cached_has_fuel;
    }
    let fuelled = fuel_storage(world, engine).and_then(|t| world.get::<LootInventory>(t)).is_some_and(|c| c.0.items.iter().any(|i| i.amount >= 1));
    let next = now + crate::rand::range_as(world, site, HAS_FUEL_SITE, 1.0, 2.0);
    if let Some(mut p) = world.get_mut::<Placed>(engine) {
        (p.boat.cached_has_fuel, p.boat.next_fuel_check) = (fuelled, next);
    }
    fuelled
}

/// port: SmallEngine.TryUseFuel — whether it pushes in the boat's fixed step at `now`. Without fuel it goes off after one
/// more push, and vanilla sets its fuel flag then.
#[crate::probe::hit]
pub fn try_use_fuel(world: &mut World, engine: Entity, now: f32) -> bool {
    if !ctx::has(world, engine, ON) {
        return false;
    }
    if !has_fuel_in(world, engine, BOAT_STEP_SITE, now) {
        ctx::set(world, engine, HAS_FUEL, true);
        ctx::set(world, engine, ON, false);
    }
    burn(world, engine);
    true
}

/// `EntityFuelSystem.TryUseFuel(Time.fixedDeltaTime, fuelPerSec)`; its analytics are not ported.
fn burn(world: &mut World, engine: Entity) {
    let Some(tank) = fuel_storage(world, engine) else { return };
    let Some(per_second) = super::sail::field(world, engine, "fuelPerSec") else {
        tracing::error!("entities.json: SmallEngine without fuelPerSec");
        return;
    };
    let slot = world.get::<LootInventory>(tank).and_then(|c| c.0.slot(0).map(|i| (c.0.items[i].uid, c.0.items[i].amount)));
    let (Some((uid, 1..)), Some(mut p)) = (slot, world.get_mut::<Placed>(engine)) else { return };
    let pending = (f64::from(p.boat.pending_fuel) + f64::from(crate::item_physics::FIXED_DT) * f64::from(per_second)) as f32;
    let used = pending.floor();
    p.boat.pending_fuel = pending - used;
    if used >= 1.0 {
        crate::vehicle::engine::torpedo::use_storage_item_amount(world, tank, uid, crate::math::cast::f32_i32(used));
    }
}

/// `EntityFuelSystem.OnFuelAddedRemoved` of the engine whose tank `storage` is, when its item is another one than at the
/// last call. TODO(exact): an item swapped for another calls back once here, twice in vanilla.
pub fn on_inventory_dirty(world: &mut World, storage: Entity) {
    let Some(engine) = crate::children::parent_of(world, storage).filter(|&e| ctx::is(world, e, CLASS)) else { return };
    let item = world.get::<LootInventory>(storage).and_then(|c| c.0.items.first().map(|i| i.uid));
    let Some(mut p) = world.get_mut::<Placed>(engine) else { return };
    if p.boat.fuel_item == item {
        return;
    }
    p.boat.fuel_item = item;
    p.boat.next_fuel_check = 0.0;
    fuel_added_removed_callback(world, engine);
}

/// port: SmallEngine.FuelAddedRemovedCallback
#[crate::probe::hit]
fn fuel_added_removed_callback(world: &mut World, engine: Entity) {
    let fuelled = has_fuel(world, engine);
    ctx::set(world, engine, HAS_FUEL, fuelled);
}

/// port: SmallEngine.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if ctx::is(world, e, CLASS) {
        let fuel_storage_id = NetworkableId(fuel_storage_id(world, e).unwrap_or(0));
        msg.small_engine = Some(Box::new(rsf_proto::generated::protobuf::SmallEngine { fuel_storage_id }));
    }
}

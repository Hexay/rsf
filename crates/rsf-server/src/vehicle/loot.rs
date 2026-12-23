//! Vehicle loot RPCs: each opens one of the vehicle's child storages through
//! `StorageContainer.PlayerOpenLoot` (`loot::panel::player_open_loot`). `IsSafe` (a vendor-bought
//! vehicle inside its safe area) is not ported: no vehicle here carries a safe area.

use bevy_ecs::prelude::*;

use super::mount::Mounted;
use super::parent_of;
use crate::base::flags::{self, ON, RESERVED11};
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::Networkable;
use crate::loot::panel::player_open_loot;
use crate::rpc_surface::{Guard as Attr, guards::test};
use crate::truth::{PrefabInfo, Prefabs, StringPool};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rpc {
    Fuel,
    Storage,
    ItemStorage,
    TorpedoStorage,
    Ammo,
}

fn rpc_of(world: &World, name: u32) -> Option<Rpc> {
    let pool = world.resource::<StringPool>();
    [
        ("RPC_OpenFuel", Rpc::Fuel),
        ("RPC_OpenStorage", Rpc::Storage),
        ("RPC_OpenItemStorage", Rpc::ItemStorage),
        ("RPC_OpenTorpedoStorage", Rpc::TorpedoStorage),
        ("SERVER_OpenAmmo", Rpc::Ammo),
    ]
    .into_iter()
    .find(|(n, _)| pool.get(n) == name)
    .map(|(_, r)| r)
}

/// Which storage field a type's handler opens and its attribute guard (`IsVisible` /
/// `MaxDistance` range); `None` when the type has no such RPC.
fn handler(info: &PrefabInfo, rpc: Rpc) -> Option<(&'static str, Guard)> {
    use Guard::*;
    let is = |t| info.is(t);
    match rpc {
        Rpc::Fuel if is("PlayerHelicopter") => Some(("fuelStoragePrefab", Visible(6.0))),
        Rpc::Fuel if ["Bike", "Snowmobile", "ModularCar", "BatteringRam", "BaseSubmarine", "DiverPropulsionVehicle", "MagnetCrane", "MotorRowboat", "HotAirBalloon"]
            .into_iter()
            .any(is) =>
        {
            Some(("fuelStoragePrefab", Free))
        }
        Rpc::Storage if is("AttackHelicopter") => Some(("rocketStoragePrefab", Visible(3.0))),
        Rpc::Storage if is("PlayerHelicopterWithFlares") => Some(("flareStoragePrefab", Visible(6.0))),
        Rpc::ItemStorage if is("Snowmobile") || is("BaseSubmarine") => Some(("itemStoragePrefab", Distance(3.0))),
        Rpc::TorpedoStorage if is("BaseSubmarine") => Some(("torpedoStoragePrefab", Distance(3.0))),
        Rpc::Ammo if is("Catapult") => Some(("ammoStoragePrefab", Visible(3.0))),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Guard {
    Free,
    Visible(f32),
    Distance(f32),
}

/// The vehicle loot RPCs; `false` when `name` is none of them.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    let Some(rpc) = rpc_of(world, name) else { return false };
    let Some(info) = super::prefab(world, target).cloned() else { return true };
    let Some((field, guard)) = handler(&info, rpc) else { return true };
    let passed = match guard {
        Guard::Free => true,
        Guard::Visible(r) => test(world, player, target, name, Attr::IsVisible(r)),
        Guard::Distance(r) => test(world, player, target, name, Attr::distance(r)),
    };
    if !passed {
        tracing::debug!(target: "rsf_server::validate", "{field} loot RPC: attribute guard");
        return true;
    }
    if !can_open(world, &info, rpc, player, target) {
        tracing::debug!(target: "rsf_server::validate", "{field} loot RPC: vehicle refused");
        return true;
    }
    let Some(storage) = child_storage(world, &info, target, field) else {
        tracing::debug!(target: "rsf_server::validate", "{field} loot RPC: no such child");
        return true;
    };
    // EntityFuelSystem.LootFuel: IsInFuelInteractionRange.
    if rpc == Rpc::Fuel && distance(world, storage, eyes_position(world, player)) > 3.0 {
        tracing::debug!(target: "rsf_server::validate", "{field} loot RPC: out of fuel range");
        return true;
    }
    player_open_loot(world, player, storage);
    true
}

/// port: BaseVehicle.CanBeLooted — with the per-type RPC bodies' checks (a dead vehicle is already
/// gone here), `Catapult.CanBeLooted`
/// (not `Reserved11`), driver-only fuel (`Snowmobile`, `MotorRowboat`), a helicopter's driver or
/// nobody, `PlayerHelicopterWithFlares` off and unmounted, `AttackHelicopter` unmounted, the
/// submarine torpedo storage mounted.
/// port: Catapult.CanBeLooted
#[crate::probe::hit]
fn can_open(world: &mut World, info: &PrefabInfo, rpc: Rpc, player: Entity, vehicle: Entity) -> bool {
    let mounted_here = world
        .get::<Mounted>(player)
        .is_some_and(|m| super::vehicle_of(world, m.seat) == Some(vehicle));
    let mounted = world.get::<Mounted>(player).is_some();
    // driver_of scans the world: only the arms that read it call it.
    let free_or_me = |d: Option<Entity>| d.is_none_or(|d| d == player);
    match rpc {
        Rpc::Fuel if info.is("Snowmobile") || info.is("MotorRowboat") => driver_of(world, vehicle) == Some(player),
        Rpc::Fuel if info.is("PlayerHelicopter") => free_or_me(driver_of(world, vehicle)),
        Rpc::Storage if info.is("AttackHelicopter") => !mounted && free_or_me(driver_of(world, vehicle)),
        Rpc::Storage => !flags::has(world, vehicle, ON) && !mounted && free_or_me(driver_of(world, vehicle)),
        Rpc::TorpedoStorage => mounted_here,
        Rpc::Ammo => !flags::has(world, vehicle, RESERVED11),
        Rpc::Fuel if info.is("ModularCar") => car_can_be_looted(world, vehicle, player),
        _ => true,
    }
}

/// port: StorageContainer.CanBeLooted's module part (each `BaseVehicleModule` ancestor) and
/// EngineStorage.CanBeLooted (its engine module) → BaseVehicleModule.CanBeLooted: off a vehicle
/// refuses; a `ModularCar` lets a player mounted on it loot, anyone else only with the lock's
/// leave (`PlayerCanUseThis`, General) and while it is off.
#[crate::probe::hit]
pub fn modules_allow_loot(world: &World, storage: Entity, player: Entity) -> bool {
    let is = |e: Entity, t: &str| super::prefab(world, e).is_some_and(|i| i.is(t));
    let mut up = parent_of(world, storage);
    if is(storage, "EngineStorage") && up.is_none_or(|m| !is(m, "VehicleModuleEngine")) {
        return false;
    }
    while let Some(e) = up {
        if is(e, "BaseVehicleModule") {
            let Some(car) = parent_of(world, e).filter(|&v| is(v, "BaseModularVehicle")) else {
                return false;
            };
            if is(car, "ModularCar")
                && !mounted_under(world, player, car)
                && (!super::modular_car::lock::player_can_use(world, car, player, false) || flags::has(world, car, ON))
            {
                return false;
            }
        }
        up = parent_of(world, e);
    }
    true
}

/// The player sits on a mountable somewhere under `vehicle`.
fn mounted_under(world: &World, player: Entity, vehicle: Entity) -> bool {
    let mut e = world.get::<Mounted>(player).map(|m| m.seat);
    while let Some(x) = e {
        if x == vehicle {
            return true;
        }
        e = parent_of(world, x);
    }
    false
}

/// `BaseVehicle.GetDriver` (`base_vehicle::get_driver`).
pub(super) fn driver_of(world: &mut World, vehicle: Entity) -> Option<Entity> {
    super::base_vehicle::get_driver(world, vehicle)
}

/// The vehicle's fuel storage child (`EntityFuelSystem.GetFuelContainer`).
pub fn fuel_storage(world: &mut World, vehicle: Entity) -> Option<Entity> {
    let want = fuel_storage_prefab(world, vehicle)?;
    child_storage_of(world, want, vehicle)
}

/// The vehicle's `fuelStoragePrefab` path, if its type has a fuel system.
pub(super) fn fuel_storage_prefab(world: &World, vehicle: Entity) -> Option<String> {
    storage_prefab(world.resource::<Prefabs>().get(world.get::<Networkable>(vehicle)?.prefab_id)?, "fuelStoragePrefab")
}

/// port: MotorRowboat.DoServerDestroy — `vehicle.vehiclesdroploot` (default on, not a convar
/// here): its `storageUnitInstance` drops its items, before the dismounts.
#[crate::probe::hit]
pub fn drop_storage_unit(world: &mut World, vehicle: Entity) {
    let Some(info) = world.get::<Networkable>(vehicle).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).filter(|i| i.is("MotorRowboat")).cloned() else { return };
    if let Some(s) = child_storage(world, &info, vehicle, "storageUnitPrefab") {
        crate::loot::drop_items(world, s);
    }
}

/// port: ModularCar.CanBeLooted — a player mounted on it, else the lock's leave (General) and the car off.
/// TODO(exact): `BaseVehicle.CanBeLooted`'s part (`IsSafe`, an owner entry).
#[crate::probe::hit]
fn car_can_be_looted(world: &World, car: Entity, player: Entity) -> bool {
    mounted_under(world, player, car)
        || (super::modular_car::lock::player_can_use(world, car, player, false) && !flags::has(world, car, ON))
}

/// ModularCar.RPC_OpenFuel's body.
pub fn open_fuel(world: &mut World, player: Entity, car: Entity) {
    let fuel = super::prefab(world, car).cloned().and_then(|i| child_storage(world, &i, car, "fuelStoragePrefab"));
    if let Some(s) = fuel
        && car_can_be_looted(world, car, player)
        && distance(world, s, eyes_position(world, player)) <= 3.0
    {
        player_open_loot(world, player, s);
    }
}

/// port: VehicleModuleStorage.TryOpen — `GetContainer().PlayerOpenLoot`; BaseVehicleModule.CanBeLooted is
/// asked with the storage's own gates (`modules_allow_loot`).
#[crate::probe::hit]
pub fn open_module_storage(world: &mut World, player: Entity, module: Entity) {
    if let Some(&s) = super::engine::car::children(world, module, "StorageContainer").first() {
        player_open_loot(world, player, s);
    }
}

/// port: VehicleModuleStorage.DoServerDestroy —`vehicle.vehiclesdroploot` (on): `GetContainer()`
/// (its storage child) drops its items.
#[crate::probe::hit]
pub fn module_storage_do_server_destroy(world: &mut World, module: Entity) {
    if !crate::deployable::ctx::is(world, module, "VehicleModuleStorage") {
        return;
    }
    if let Some(&s) = super::engine::car::children(world, module, "StorageContainer").first() {
        crate::loot::drop_items(world, s);
    }
}

/// port: RHIB.AdminKillNoLoot — the storage's `dropsLoot` off: ours' drop of an undroppable
/// container only discards its inventory, so that goes first; `killMountedNPCs` AdminKills each
/// seat's HumanNPC (mount point order = seat net id order); then `AdminKill` (`Kill(Gib)`).
#[crate::probe::port(this = boat, vector = admin_kill_no_loot_vector)]
pub fn admin_kill_no_loot(world: &mut World, boat: Entity, kill_mounted_npcs: bool) {
    use rsf_net::DestroyMode;
    let info = world.get::<Networkable>(boat).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).cloned();
    if let Some(s) = info.and_then(|i| child_storage(world, &i, boat, "storageUnitPrefab")) {
        world.entity_mut(s).remove::<crate::loot::LootInventory>();
    }
    if kill_mounted_npcs {
        for seat in super::seats::seats_of(world, boat) {
            let npc = super::mount::mounted_on(world, seat).filter(|&p| crate::deployable::ctx::is(world, p, "HumanNPC"));
            if let Some(p) = npc {
                crate::entity::kill::kill_mode(world, p, DestroyMode::GIB);
            }
        }
    }
    crate::entity::kill::kill_mode(world, boat, DestroyMode::GIB);
}

fn admin_kill_no_loot_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let (boat, kill) = {
        let mut cx = Cx::new(world, v);
        (Entity::from_probe(&mut cx, "this")?, bool::from_probe(&mut cx, "killMountedNPCs")?)
    };
    admin_kill_no_loot(world, boat, kill);
    Ok(None)
}

/// The vehicle's child spawned from `field`'s prefab (`fuelStorageInstance` and the like).
pub(super) fn child_storage(world: &mut World, info: &PrefabInfo, vehicle: Entity, field: &str) -> Option<Entity> {
    child_storage_of(world, storage_prefab(info, field)?, vehicle)
}

/// `field`'s storage prefab path in the vehicle's truth fields.
fn storage_prefab(info: &PrefabInfo, field: &str) -> Option<String> {
    Some(info.fields.vehicle.as_ref()?.storages.iter().find(|(k, _)| k == field)?.1.clone())
}

/// The vehicle's child whose prefab is `want`.
fn child_storage_of(world: &mut World, want: String, vehicle: Entity) -> Option<Entity> {
    let kids = crate::children::parented_children(world, vehicle);
    storage_among(world, &want, vehicle, &kids)
}

/// The first of the vehicle's `kids` (`parented_children`) whose prefab is `want`.
pub(super) fn storage_among(world: &World, want: &str, vehicle: Entity, kids: &[Entity]) -> Option<Entity> {
    kids.iter().copied().find(|&e| e != vehicle && world.get::<Networkable>(e).is_some_and(|n| is_prefab(world, want, n.prefab_id)))
}

/// The fuel storage child's net id, read-only (a save's): a scan of the entities parented to it.
pub fn fuel_storage_id(world: &World, vehicle: Entity) -> Option<u64> {
    storage_id(world, vehicle, "fuelStoragePrefab")
}

/// The net id of the vehicle's child spawned from `field`'s prefab, read-only (as [`fuel_storage_id`]).
pub fn storage_id(world: &World, vehicle: Entity, field: &str) -> Option<u64> {
    let want = storage_prefab(world.resource::<Prefabs>().get(world.get::<Networkable>(vehicle)?.prefab_id)?, field)?;
    let mut q = world.try_query::<(Entity, &Networkable)>()?;
    q.iter(world)
        .find(|(e, n)| *e != vehicle && is_prefab(world, &want, n.prefab_id) && crate::children::parent_of(world, *e) == Some(vehicle))
        .map(|(_, n)| n.id.0)
}

fn is_prefab(world: &World, want: &str, id: u32) -> bool {
    // A prefab-nested storage is dumped as `Type:name`.
    let name = want.rsplit(':').next().unwrap_or(want);
    world.resource::<Prefabs>().get(id).is_some_and(|p| {
        if !p.path.is_ascii() {
            let path = p.path.to_lowercase();
            return path == want || path.rsplit('/').next().and_then(|f| f.strip_suffix(".prefab")) == Some(name);
        }
        let file = p.path.rsplit('/').next().unwrap_or(&p.path);
        p.path.eq_ignore_ascii_case(want) && !want.bytes().any(|b| b.is_ascii_uppercase())
            || file.len() == name.len() + 7
                && file[name.len()..].eq_ignore_ascii_case(".prefab")
                && file[..name.len()].eq_ignore_ascii_case(name)
                && !name.bytes().any(|b| b.is_ascii_uppercase())
    })
}

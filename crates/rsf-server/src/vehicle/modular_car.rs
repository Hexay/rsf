//! A spawned `ModularCar`'s items: the `ModularVehicleInventory` (module and chassis containers,
//! the chassis item), a module item before each preset module's entity (the car's template
//! children), and the admin bonus (fuel, engine parts). A loaded car's: `modular_load`. Module
//! editing on a lift: `edit`.

pub mod edit;
mod lift_fields;
pub mod lift_hold;
pub mod lock;
pub(crate) mod vector;
pub(crate) mod vector_items;

use bevy_ecs::prelude::*;

use crate::entity::invoke::Invoke;
use crate::entity::{NetIds, NetworkDirty};
use crate::item::container::Accept;
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::persist::load::SavedRecord;
use crate::truth::modular_car::ModularFields;
use crate::vehicle::conditionals::data::ModuleData;
use crate::truth::{ItemDefinitions, Prefabs};

const SPAWN_ROLLS: &str = "ModularCar.SpawnPreassignedModules";
pub const ADMIN_BONUS: &str = "ModularCar.HandleAdminBonus";

/// The rolled `ModularCarPresetConfig`: its module prefab per socket, spawned with the car's
/// children ([`crate::vehicle::modular_preset`]); taken when they are.
#[derive(Component, Debug, Clone)]
pub struct PresetModules(pub Vec<Option<u32>>);

/// `ModularVehicleInventory.moduleContainer` / `chassisContainer` (never saved), and the car's
/// `AttachedModuleEntities` (`super::attached_modules`).
#[derive(Component, Debug, Clone)]
pub struct ModularInventory {
    pub modules: ItemContainer,
    pub chassis: ItemContainer,
    pub attached: Vec<Entity>,
}

fn fields(world: &World, e: Entity) -> Option<ModularFields> {
    super::prefab(world, e).and_then(|i| i.fields.base.modular.clone())
}

fn is(world: &World, e: Entity, t: &str) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is(t))
}

fn create(world: &mut World, def: Option<i32>, amount: i32) -> Option<Item> {
    crate::item_create::create(world, def?, amount)
}

/// port: BaseModularVehicle.ServerInit's `new ModularVehicleInventory(giveUID: true)` (module
/// container, chassis container, then the chassis item in slot 0) and ModularCar.ServerInit's
/// `SpawnPreassignedModules` preset roll and `Invoke(HandleAdminBonus, 0)`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(m) = fields(world, e).filter(|m| m.sockets > 0) else { return };
    if world.get::<SavedRecord>(e).is_some() || world.get::<ModularInventory>(e).is_some() {
        return;
    }
    let uid = world.resource_mut::<NetIds>().take().0;
    let mut modules = ItemContainer::server_initialize(uid, m.sockets, 0, 0, Accept::Any);
    modules.max_stack_size = 1;
    let uid = world.resource_mut::<NetIds>().take().0;
    let mut chassis = ItemContainer::server_initialize(uid, 1, 0, 0, Accept::Any);
    let def = world.resource::<ItemDefinitions>().iter().find(|d| d.chassis_sockets == Some(m.sockets)).map(|d| d.itemid);
    chassis.max_stack_size = 1;
    chassis.allowed_items = def.into_iter().collect();
    if let Some(item) = create(world, def, 1) {
        let _ = chassis.insert(item);
    }
    world.entity_mut(e).insert(ModularInventory { modules, chassis, attached: Vec::new() });
    let Some(s) = m.spawn.filter(|s| s.configurations > 0) else { return schedule_decay(world, e) };
    let roll = crate::rand::range_int(world, SPAWN_ROLLS, 0, s.configurations);
    let car = crate::entity::spawn::template_id(world, e);
    let preset = world.get_resource::<ModuleData>().zip(car).and_then(|(d, c)| d.presets.get(&c)?.get(roll as usize).cloned());
    match preset {
        // its modules spawn with the car's children, then `after_preset`
        Some(p) => {
            world.entity_mut(e).insert(PresetModules(p));
        }
        None => after_preset(world, e),
    }
}

fn schedule_decay(world: &mut World, car: Entity) {
    super::decay::schedule_decay(world, car, super::decay::CAR, "ModularCar.ServerInit");
}

/// The end of SpawnPreassignedModules,`Invoke(HandleAdminBonus, 0)` (after the modules' own
/// ServerInit invokes), then ServerInit's DecayTick.
pub fn after_preset(world: &mut World, car: Entity) {
    crate::entity::invoke_lockstep::invoke(world, car, Invoke::AdminBonus, 0.0);
    schedule_decay(world, car);
}

/// port: ModularCar.SpawnPreassignedModules — its per-socket `ItemManager.Create` (condition × the start health
/// roll) and `TryAddModule`, whose module entity is `module` — a template child of `car`, or the
/// rolled preset's at `socket` (`modular_preset`). Returns the item's condition for `set_up_module`.
#[crate::probe::hit]
pub fn before_module(world: &mut World, car: Entity, module: u32, socket: Option<i32>) -> Option<f32> {
    if world.get::<ModularInventory>(car).is_none() || !world.resource::<Prefabs>().get(module).is_some_and(|p| p.is("BaseVehicleModule")) {
        return None;
    }
    let s = fields(world, car).and_then(|m| m.spawn)?;
    let def = world.resource::<ItemDefinitions>().iter().find(|d| d.vehicle_module == Some(module)).map(|d| d.itemid);
    let mut item = create(world, def, 1)?;
    let health = crate::rand::range(world, SPAWN_ROLLS, s.min_start_health, s.max_start_health);
    if let Some((c, max)) = item.condition.as_mut() {
        *c = *max * health;
    }
    let condition = item.condition.map(|(c, _)| c);
    if let Some(slot) = socket {
        item.position = slot;
    }
    if let Some(mut inv) = world.get_mut::<ModularInventory>(car) {
        let _ = inv.modules.insert(item);
    }
    condition
}

/// port: BaseModularVehicle.SetUpModule — `InitializeHealth(item condition)` (the template
/// child's own saved health is the truth run's roll) and a network update when below max.
#[crate::probe::hit(vector = vector::set_up)]
pub fn set_up_module(world: &mut World, module: Entity, condition: f32) {
    let max = super::prefab(world, module).map(|i| i.id).and_then(|id| crate::combat::hurt::vehicle_module_max_health(world, id));
    if crate::combat::hurt::store_health(world, module, condition).is_none() {
        return;
    }
    crate::combat::hurt::set_dead(world, module, false);
    if max.is_some_and(|m| condition < m) {
        world.entity_mut(module).insert(NetworkDirty);
    }
}

/// The invoked ModuleEntityAdded's RefreshConditionals, which sees the item's health.
pub fn refresh_after_set_up(world: &mut World, module: Entity) {
    if let Some(car) = crate::entity::bounds::parent_entity(world, module) {
        super::conditionals::refresh_car(world, car);
        super::conditionals::camper::post_conditional_refresh(world, module);
    }
}

/// port: ModularCar.HandleAdminBonus → AdminFixUp(tier): BaseVehicle.AdminFixUp's `FillFuel`
/// (the fuel storage's allowed item, one full stack), then each attached module's — an engine's
/// `EngineStorage.AdminAddParts` (a full-condition part of the tier per slot) — and their
/// network updates.
#[crate::probe::hit]
pub fn admin_bonus(world: &mut World, car: Entity) {
    let Some(tier) = fields(world, car).and_then(|m| m.spawn).map(|s| s.admin_tier).filter(|t| (1..=3).contains(t)) else { return };
    let kids = crate::children::children_of(world, car);
    let fuel_path = super::prefab(world, car).and_then(|i| i.fields.vehicle.as_ref()).and_then(|v| {
        v.storages.iter().find(|(k, _)| k == "fuelStoragePrefab").map(|(_, p)| p.clone())
    });
    let fuel = kids.iter().copied().find(|&k| super::prefab(world, k).is_some_and(|i| Some(i.path.to_lowercase()) == fuel_path));
    if let Some(fuel) = fuel {
        fill_fuel(world, fuel);
    }
    world.entity_mut(car).insert(NetworkDirty);
    let modules: Vec<Entity> = kids.into_iter().filter(|&k| is(world, k, "BaseVehicleModule")).collect();
    for module in modules {
        if is(world, module, "VehicleModuleEngine") {
            let storage = crate::children::children_of(world, module).into_iter().find(|&k| is(world, k, "EngineStorage"));
            if let Some(storage) = storage {
                add_parts(world, storage, tier);
            }
        }
        world.entity_mut(module).insert(NetworkDirty);
    }
}

/// port: EntityFuelSystem.FillFuel — `inventory.AddItem(allowedItem, allowedItem.stackable)`.
#[crate::probe::hit]
fn fill_fuel(world: &mut World, storage: Entity) {
    let name = super::prefab(world, storage).and_then(|i| i.fields.base.storage_allowed_items.first().cloned());
    let def = name.and_then(|n| world.resource::<ItemDefinitions>().by_name(&n).map(|d| (d.itemid, d.stackable)));
    let Some(item) = def.and_then(|(id, n)| create(world, Some(id), n)) else { return };
    let Some(mut c) = world.get::<LootInventory>(storage).map(|l| l.0.clone()) else { return };
    let _ = crate::loot::move_to_gated(world, storage, &mut c, item);
    world.entity_mut(storage).insert(LootInventory(c));
}

/// port: EngineStorage.AdminAddParts — what the slots held removed, then per slot j the
/// `slotTypes[j]` part of `tier` at full condition, into slot j.
#[crate::probe::hit]
fn add_parts(world: &mut World, storage: Entity, tier: i32) {
    let Some(mut c) = world.get::<LootInventory>(storage).map(|l| l.0.clone()) else { return };
    let slots = fields(world, storage).map(|m| m.engine_slots).unwrap_or_default();
    c.items.clear();
    for j in 0..c.capacity {
        let Some(kind) = slots.get(j as usize) else { continue };
        let def = world.resource::<ItemDefinitions>().iter().find(|d| d.engine_item.as_ref().is_some_and(|(k, t)| k == kind && *t == tier)).map(|d| d.itemid);
        let Some(mut item) = create(world, def, 1) else { continue };
        if let Some((cond, max)) = item.condition.as_mut() {
            *cond = *max;
        }
        item.position = j;
        let _ = c.insert(item);
    }
    c.dirty = true;
    world.entity_mut(storage).insert(LootInventory(c));
}

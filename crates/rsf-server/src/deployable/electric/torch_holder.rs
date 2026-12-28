//! `TorchDeployableLightSource`, the wall torch holder: a `TorchWeapon` child stands for the torch in slot 0, lit and
//! put out with the holder; a lit torch loses condition every second.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

use super::{Timer, timer};
use crate::base::flags::{BROKEN, ON, RESERVED1, RESERVED4};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::bounds::StoredRotation;
use crate::entity::rpc_server::RpcError;
use crate::entity::spawn::{create_prefab_with, finish_entity};
use crate::events::raw_field;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::math::unity::{self, transform};
use crate::truth::{ItemDefinitions, Prefabs};

pub const CLASS: &str = "TorchDeployableLightSource";
/// `Flags.Reserved1`: a torch stands in the holder; on the torch, that it is a holder's.
const HAS_TORCH: i32 = RESERVED1;
const USE_BUILT_IN_FX: i32 = RESERVED4;
const TICK_LOSS: f32 = 1.0 / 12.0;

fn current_torch(world: &World, e: Entity) -> Option<&Item> {
    let c = &world.get::<LootInventory>(e)?.0;
    c.items.get(c.slot(0)?)
}

/// `spawnedTorch`; the item's own held entity may be a child of the holder too, without `Reserved1`.
fn spawned_torch(world: &mut World, e: Entity) -> Option<Entity> {
    crate::children::parented_children(world, e)
        .into_iter()
        .find(|&c| ctx::is(world, c, "TorchWeapon") && ctx::has(world, c, HAS_TORCH))
}

fn is_item(world: &World, name: Option<&Value>, itemid: i32) -> bool {
    let name = name.and_then(Value::as_str).and_then(|s| s.strip_prefix("item:"));
    name.is_some() && world.resource::<ItemDefinitions>().get(itemid).map(|d| d.shortname.as_str()) == name
}

fn allowed_torch(world: &World, e: Entity, itemid: i32) -> Option<Value> {
    let all = raw_field(world, e, "AllowedTorches")?;
    all.as_array()?.iter().find(|t| is_item(world, t.get("torch"), itemid)).cloned()
}

/// port: TorchDeployableLightSource.ItemFilter
#[crate::probe::hit]
pub fn item_filter(world: &World, e: Entity, itemid: i32) -> bool {
    allowed_torch(world, e, itemid).is_some()
}

/// port: TorchDeployableLightSource.ShouldUseBuiltInFx
#[crate::probe::hit]
fn should_use_built_in_fx(world: &World, e: Entity, itemid: i32) -> bool {
    let items = raw_field(world, e, "BuiltInFxItems");
    items.as_ref().and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| is_item(world, Some(v), itemid)))
}

fn vec(v: Option<&Value>) -> Vec3 {
    let f = |k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_f64).map_or(0.0, |x| x as f32);
    v3(f("x"), f("y"), f("z"))
}

/// port: TorchDeployableLightSource.GetTorchSpawn
#[crate::probe::hit]
fn get_torch_spawn(world: &World, e: Entity, itemid: i32) -> (Vec3, Quat) {
    let mut chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let root = ctx::prefab(world, e).and_then(|p| world.resource::<Prefabs>().field_poses.get(p.id, "TorchRoot"));
    if let Some(p) = root {
        chain.push(transform::Local { position: p.position, rotation: p.rotation, scale: p.lossy_scale });
    }
    let rotation = transform::world_rotation(&chain);
    match allowed_torch(world, e, itemid) {
        Some(t) => {
            let turned = unity::mul(rotation, unity::euler(vec(t.get("rotationOffset"))));
            (transform::transform_point(&chain, vec(t.get("offset"))), turned)
        }
        None => (transform::world_position(&chain), rotation),
    }
}

/// port: TorchDeployableLightSource.UpdateTorch
/// TODO(exact): `spawnedTorchDef` is unsaved, so vanilla spawns a loaded holder's torch anew on its first change (and
/// keeps it when the item leaves); here it is what the standing torch's prefab says.
#[crate::probe::hit]
fn update_torch(world: &mut World, e: Entity) {
    let item = current_torch(world, e).filter(|i| !i.is_broken()).map(|i| i.itemid);
    let wanted = item.and_then(|id| world.resource::<ItemDefinitions>().get(id)?.held_entity);
    let standing = spawned_torch(world, e);
    let prefab = standing.and_then(|t| ctx::prefab(world, t)).map(|p| p.id);
    let mut changed = false;
    if prefab != wanted {
        let fx = item.is_some_and(|id| should_use_built_in_fx(world, e, id));
        changed |= ctx::set_local(world, e, USE_BUILT_IN_FX, fx);
        if let Some(t) = standing {
            crate::entity::kill::kill(world, t);
        }
        if let (Some(id), Some(prefab)) = (item, wanted) {
            spawn_torch(world, e, id, prefab);
        } else {
            changed |= ctx::set_local(world, e, ON, false);
        }
    }
    let has = spawned_torch(world, e).is_some();
    changed |= ctx::set_local(world, e, HAS_TORCH, has);
    if !has {
        ctx::cancel(world, e, timer(Timer::TorchDurability));
    }
    if changed {
        ctx::update(world, e);
    }
}

fn spawn_torch(world: &mut World, e: Entity, itemid: i32, prefab: u32) {
    let (pos, rot) = get_torch_spawn(world, e, itemid);
    let stored = StoredRotation::new(rot);
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(torch) = create_prefab_with(world, None, prefab, pos.into(), stored.euler, one, stored) else { return };
    crate::children::parenting::set_parent(world, torch, Some(e), 0, true, false);
    ctx::set_local(world, torch, HAS_TORCH, true);
    finish_entity(world, torch);
}

/// port: TorchDeployableLightSource.OnItemAddedOrRemoved
#[crate::probe::hit]
pub fn on_item_added_or_removed(world: &mut World, e: Entity) {
    update_torch(world, e);
}

/// port: TorchDeployableLightSource.RequestTurnOnOff
#[crate::probe::hit]
pub fn request_turn_on_off(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let wants_on = rpc.read().bool().or_kick(rpc)?;
    try_toggle(world, rpc.target, wants_on);
    Ok(())
}

/// port: TorchDeployableLightSource.TryToggle — the torch's own `On` only: no `OnFire`, no `UseFuel`.
#[crate::probe::hit]
pub fn try_toggle(world: &mut World, e: Entity, wants_on: bool) {
    if current_torch(world, e).is_none() {
        return;
    }
    let Some(torch) = spawned_torch(world, e) else { return };
    ctx::set(world, torch, ON, wants_on);
    ctx::set(world, e, ON, wants_on);
    if ctx::has(world, e, HAS_TORCH) && wants_on {
        ctx::invoke_repeating(world, e, timer(Timer::TorchDurability), 1.0, 1.0);
    } else {
        ctx::cancel(world, e, timer(Timer::TorchDurability));
    }
}

/// port: TorchDeployableLightSource.CanIgnite
#[crate::probe::hit]
pub fn can_ignite(world: &World, e: Entity) -> bool {
    ctx::has(world, e, HAS_TORCH) && !ctx::has(world, e, ON)
}

/// The repeating `TickTorchDurability`.
pub fn durability_timer(world: &mut World, e: Entity) {
    ctx::rearm(world, e, timer(Timer::TorchDurability), 1.0);
    tick_torch_durability(world, e);
}

/// port: TorchDeployableLightSource.TickTorchDurability
/// TODO(exact): `IsAlwaysOn` (convar `creative.alwaysOnEnabled`, default off) and `OnLoseCondition` for plugins.
#[crate::probe::hit]
fn tick_torch_durability(world: &mut World, e: Entity) {
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(i) = inv.0.slot(0) else { return };
    let (dirty, broke) = inv.0.items[i].lose_condition(TICK_LOSS);
    if dirty || broke {
        inv.0.dirty = true;
    }
    if broke {
        let item = inv.0.items[i].clone();
        on_broken(world, e, &item);
    }
}

/// `Item.OnBroken` of the holder's item: no owner player, so no toast and no effects.
fn on_broken(world: &mut World, e: Entity, item: &Item) {
    if let Some(held) = crate::farming::entity_of(world, item.held_entity) {
        ctx::set(world, held, BROKEN, true);
    }
    let def = world.resource::<ItemDefinitions>().get(item.itemid);
    let repairable = def.is_some_and(|d| d.repairable || d.mod_fields("ItemModRepair").is_some());
    if !repairable || item.condition.is_some_and(|(_, max)| max <= 5.0) {
        crate::item::removes::queue_loot(world, e, item.uid);
    }
}

/// port: TorchDeployableLightSource.PostServerLoad — the grid's part is `io::splash_targets`'.
#[crate::probe::hit]
fn torch_post_server_load(world: &mut World, e: Entity) {
    let on = ctx::has(world, e, ON);
    if let Some(torch) = spawned_torch(world, e) {
        ctx::set(world, torch, ON, on);
    }
    if on && ctx::has(world, e, HAS_TORCH) {
        ctx::invoke_repeating(world, e, timer(Timer::TorchDurability), 1.0, 1.0);
    }
}

pub fn post_server_load(world: &mut World) {
    let all: Vec<Entity> = world.query_filtered::<Entity, With<LootInventory>>().iter(world).collect();
    for e in all {
        if ctx::is(world, e, CLASS) {
            torch_post_server_load(world, e);
        }
    }
}

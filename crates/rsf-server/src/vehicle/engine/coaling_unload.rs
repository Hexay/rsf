//! `CoalingTower` empties the wagon under it into its ore or fuel storage, a tenth every 4 s; those storages' fill level.
//! TODO(exact): the ore levels' colliders (`SetVisualOreLevel` of the wagon and of `OreHopper`).

use bevy_ecs::prelude::*;
use rsf_unity::mathf;

use super::coaling_tower::{LINED_UP, Status, Timer, get_active_unloadable, tower, tower_mut};
use super::wagon_loot;
use crate::admin::containers::with_inventory;
use crate::base::flags::{BUSY, RESERVED8};
use crate::children::parent_of;
use crate::deployable::Timer as Family;
use crate::deployable::ctx::{self, Args};
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::{NetIds, Networkable};
use crate::item::moves::{Containers, MoveOpts, Moving};
use crate::item::take::{Want, splitter, take};
use crate::item::{Item, ItemContainer};
use crate::truth::ItemDefinitions;
use crate::truth::trains::TrainTracks;

pub const REPEAT: f32 = 4.0;
/// `vacuumStartDelay` on the prefab
const VACUUM_START_DELAY: f32 = 2.25;
const STORAGE: &str = "PercentFullStorageContainer";
const HOPPER: &str = "OreHopper";
const LOOT_WAGON: &str = "TrainCarUnloadableLoot";

const BEGIN: Family = Family::CoalingTower(Timer::BeginUnload);
const EMPTY: Family = Family::CoalingTower(Timer::EmptyTenPercent);

/// port: CoalingTower.GetOreStorage
/// port: CoalingTower.GetFuelStorage — `ore` false.
#[crate::probe::hit]
pub fn get_storage(world: &World, e: Entity, ore: bool) -> Option<Entity> {
    let mut q = world.try_query_filtered::<Entity, With<Networkable>>()?;
    q.iter(world).find(|&c| parent_of(world, c) == Some(e) && ctx::is(world, c, STORAGE) && ctx::is(world, c, HOPPER) == ore)
}

fn wagon_type(world: &World, wagon: Entity) -> Option<String> {
    crate::vehicle::prefab(world, wagon)?.fields.vehicle.as_ref()?.wagon_type.clone()
}

/// The output the wagon's load goes to: `Fuel`'s own, else the hopper.
fn output(world: &World, e: Entity, wagon: Entity) -> Option<Entity> {
    get_storage(world, e, wagon_type(world, wagon).as_deref() != Some("Fuel"))
}

/// port: PercentFullStorageContainer.GetPercentFull
#[crate::probe::hit]
fn get_percent_full(world: &World, storage: Entity) -> f32 {
    let Some(c) = crate::loot::source::get(world, None, storage) else { return 0.0 };
    let defs = world.resource::<ItemDefinitions>();
    let stacks = c.items.iter().map(|i| i.amount as f32 / defs.get(i.itemid).map_or(1, |d| d.stackable) as f32);
    stacks.fold(0.0, |sum, part| sum + part) / c.capacity as f32
}

/// port: PercentFullStorageContainer.Save
#[crate::probe::hit]
pub fn save_percent(world: &World, storage: Entity, _: SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    msg.simple_int.get_or_insert_default().value = mathf::ceil_to_int(get_percent_full(world, storage) * 100.0);
}

/// port: PercentFullStorageContainer.OnInventoryDirty
#[crate::probe::hit]
pub fn on_inventory_dirty(world: &mut World, storage: Entity) {
    if !ctx::is(world, storage, STORAGE) {
        return;
    }
    let percent = get_percent_full(world, storage);
    let Some(mut t) = world.get_resource_mut::<TrainTracks>() else { return };
    if t.live.percent_full.insert(storage, percent) != Some(percent) {
        ctx::update(world, storage);
    }
}

/// port: CoalingTower.OutputBinIsFull
#[crate::probe::hit]
fn output_bin_is_full(world: &World, e: Entity) -> bool {
    let Some(wagon) = get_active_unloadable(world, e).filter(|&w| !ctx::is(world, w, LOOT_WAGON)) else { return false };
    output(world, e, wagon).is_some_and(|s| get_percent_full(world, s) == 1.0)
}

/// port: CoalingTower.CanUnloadNow
#[crate::probe::hit]
fn can_unload_now(world: &World, e: Entity) -> Result<(), Status> {
    if !ctx::has(world, e, LINED_UP) {
        Err(Status::NoTrainCar)
    } else if output_bin_is_full(world, e) {
        Err(Status::OutputIsFull)
    } else if !ctx::has(world, e, RESERVED8) {
        // vanilla refuses with NoError
        Err(Status::NoError)
    } else {
        Ok(())
    }
}

/// port: CoalingTower.TryUnloadActiveWagon
#[crate::probe::hit]
pub fn try_unload_active_wagon(world: &mut World, e: Entity) -> Result<(), Status> {
    get_active_unloadable(world, e).ok_or(Status::NoTrainCar)?;
    can_unload_now(world, e)?;
    ctx::set(world, e, BUSY, true);
    ctx::invoke(world, e, BEGIN, VACUUM_START_DELAY);
    Ok(())
}

/// port: CoalingTower.WagonBeginUnloadAnim
#[crate::probe::hit]
pub fn wagon_begin_unload_anim(world: &mut World, e: Entity) {
    let loaded = get_active_unloadable(world, e).filter(|&w| wagon_loot::try_get_loot_type(world, w).is_some());
    let index = loaded.and_then(|w| world.get::<Restored>(w)?.0.base_train.as_deref().map(|b| b.loot_type_index));
    let Some((wagon, index)) = loaded.zip(index) else { return ctx::set(world, e, BUSY, false) };
    let Some(t) = tower_mut(world, e) else { return };
    t.unloading = Some(wagon);
    if std::mem::replace(&mut t.loot_type_index, index) != index {
        ctx::update(world, e);
    }
    // TrainCarUnloadable.BeginUnloadAnimation
    let percent = wagon_loot::get_ore_percent(world, wagon).unwrap_or(0.0);
    ctx::rpc_group(world, wagon, "RPC_AnimateUnload", Args::new().f32(percent));
    ctx::invoke_repeating(world, e, EMPTY, 0.0, REPEAT);
}

/// port: CoalingTower.EmptyTenPercent
#[crate::probe::hit]
pub fn empty_ten_percent(world: &mut World, e: Entity) {
    if let Some(end) = empty_a_tenth(world, e) {
        end_empty_process(world, e, end);
    }
}

/// One tenth; the status it ends with.
fn empty_a_tenth(world: &mut World, e: Entity) -> Option<Status> {
    if !ctx::has(world, e, RESERVED8) {
        return Some(Status::GenericError);
    }
    let under = get_active_unloadable(world, e);
    let unloading = tower(world, e).and_then(|t| t.unloading);
    let Some(wagon) = under.filter(|_| under == unloading && ctx::has(world, e, LINED_UP)) else { return Some(Status::NoTrainCar) };
    let storage = wagon_loot::get_storage_container(world, wagon);
    let Some((storage, option)) = storage.zip(wagon_loot::try_get_loot_type(world, wagon)) else { return Some(Status::NoTrainCar) };
    let Some(output) = output(world, e, wagon).filter(|&o| crate::loot::source::get(world, None, o).is_some()) else {
        return Some(Status::GenericError);
    };
    let amount = mathf::round_to_int(option.max as f32 / 10.0);
    let fits = move_load(world, storage, output, option.itemid, amount, ctx::is(world, wagon, LOOT_WAGON));
    if wagon_loot::get_ore_percent(world, wagon) == Some(0.0) {
        Some(Status::NoError)
    } else {
        (!fits).then_some(Status::OutputIsFull)
    }
}

/// `amount` of the item out of the wagon into `output`, or gone for good (`discard`); false when some of it came back.
fn move_load(world: &mut World, storage: Entity, output: Entity, itemid: i32, amount: i32, discard: bool) -> bool {
    let go = |world: &mut World, from: &mut ItemContainer, to: &mut ItemContainer| {
        world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut ids = world.resource_mut::<NetIds>();
            move_between(&defs, || ids.take().0, (from, to), Want { itemid, amount, take_broken: true, redirect: false }, discard)
        })
    };
    let moved = with_inventory(world, storage, |world, from| {
        if discard {
            // the output stays clean: no `OnInventoryDirty`
            let mut nowhere = from.clone();
            return Some(go(world, from, &mut nowhere));
        }
        with_inventory(world, output, |world, to| go(world, from, to))
    });
    moved.flatten().unwrap_or(true)
}

fn move_between(defs: &ItemDefinitions, uid: impl FnMut() -> u64, (from, to): (&mut ItemContainer, &mut ItemContainer), want: Want, discard: bool) -> bool {
    let mut cs = Containers([from.clone(), to.clone(), to.clone()]);
    let mut taken: Vec<Item> = Vec::new();
    take(&mut cs, 0, defs, want, &mut taken, &mut splitter(uid, None));
    let mut fits = true;
    if !discard {
        for item in taken {
            if let Err(back) = cs.move_to_container(defs, Moving::Loose(item), 1, -1, MoveOpts::default()) {
                // vanilla leaves the rest of the list lying nowhere; a tenth is one item but for the last
                let _ = cs.move_to_container(defs, Moving::Loose(back), 0, -1, MoveOpts::default());
                fits = false;
                break;
            }
        }
    }
    let Containers([a, b, _]) = cs;
    (*from, *to) = (a, b);
    fits
}

/// port: CoalingTower.EndEmptyProcess
#[crate::probe::hit]
pub(super) fn end_empty_process(world: &mut World, e: Entity, status: Status) {
    ctx::cancel(world, e, EMPTY);
    ctx::cancel(world, e, BEGIN);
    let wagon = tower_mut(world, e).and_then(|t| t.unloading.take()).filter(|&w| world.get::<Networkable>(w).is_some());
    if let Some(wagon) = wagon {
        wagon_end_empty_process(world, wagon);
    }
    ctx::set_local(world, e, BUSY, false);
    ctx::update(world, e);
    if status != Status::NoError {
        ctx::rpc_group(world, e, "ActionFailed", Args(vec![status as u8, 0]));
    }
}

/// port: TrainCarUnloadable.EndEmptyProcess
#[crate::probe::hit]
fn wagon_end_empty_process(world: &mut World, wagon: Entity) {
    let percent = wagon_loot::get_ore_percent(world, wagon).unwrap_or(0.0);
    if percent <= 0.0
        && let Some(b) = world.get_mut::<Restored>(wagon).and_then(|r| r.into_inner().0.base_train.as_deref_mut())
    {
        (b.loot_type_index, b.loot_percent) = (-1, 0.0);
    }
    if percent <= 0.0 {
        super::wagon_crates::unlock(world, wagon);
    }
    ctx::rpc_group(world, wagon, "RPC_StopAnimateUnload", Args::new().f32(percent));
    if let Some(mut v) = world.get_mut::<crate::vehicle::Vehicle>(wagon) {
        v.train_decay.decaying_for = 0.0;
    }
}

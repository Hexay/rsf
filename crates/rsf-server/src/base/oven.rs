//! `BaseOven` (campfire, furnace): slot layout and item rules (`ItemFilter`, `GetIdealSlot`),
//! on/off (`SVSwitch`, `StartCooking`, `StopCooking`), `UpdateIsCooking`, the container's
//! temperature and the snapshot. The cook loop is `cook`.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BaseOven as ProtoOven, Entity as ProtoEntity};

use super::flags::{self, ON, RESERVED10};
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::sim::SimTime;
use crate::truth::base_fields::OvenFields;
use crate::truth::{ItemDefinitions, Prefabs};

pub const SV_SWITCH: u32 = 4_167_839_872;
/// `Item.Flag.OnFire` / `Cooking`.
pub const ITEM_ON_FIRE: i32 = 4;
pub const ITEM_COOKING: i32 = 0x10;
const CONTAINER_LOCKED: (&str, &str) = ("error_containerlocked", "Container locked");

/// An oven's cook-queue membership and `lastCookUpdate` (`TimeSince`: the time it counts from).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct Oven {
    pub queued: bool,
    pub last_cook: f32,
}

pub fn fields(world: &World, e: Entity) -> Option<OvenFields> {
    let n = world.get::<crate::entity::Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.fields.base.oven.clone()
}

/// `BaseOven.cookingTemperature`.
pub fn cooking_temperature(f: &OvenFields) -> f32 {
    match f.temperature.as_str() {
        "Fractioning" => 1500.0,
        "Cooking" => 200.0,
        "Smelting" => 1000.0,
        "Warming" => 50.0,
        "Compost" => 30.0,
        _ => 15.0,
    }
}

/// `[_inputSlotIndex, _outputSlotIndex)` and the output range's end.
pub fn ranges(f: &OvenFields) -> (i32, i32, i32) {
    let input = f.fuel_slots;
    let output = input + f.input_slots;
    (input, output, output + f.output_slots)
}

/// port: BaseOven.IsBurnableItem
#[crate::probe::hit]
pub fn is_burnable(defs: &ItemDefinitions, f: &OvenFields, item: &Item) -> bool {
    let Some(d) = defs.get(item.itemid) else {
        return false;
    };
    d.base.as_ref().is_some_and(|b| b.burnable.is_some())
        && f.fuel_type.as_ref().is_none_or(|t| *t == d.shortname)
}

/// port: BaseOven.IsMaterialInput — cookable within `[lowTemp, highTemp]`.
#[crate::probe::hit]
fn is_material_input(defs: &ItemDefinitions, f: &OvenFields, item: &Item) -> bool {
    let t = cooking_temperature(f);
    defs.get(item.itemid)
        .and_then(|d| d.base.as_ref()?.cookable.as_ref())
        .is_some_and(|c| !(c.low_temp as f32 > t || (c.high_temp as f32) < t))
}

/// port: BaseOven.BuildMaterialOutputCache's set for one temperature: everything cookable at it
/// turns into.
#[derive(Resource, Debug, Default)]
pub struct OutputCache(HashMap<u32, HashSet<i32>>);

fn material_outputs(defs: &ItemDefinitions, t: f32) -> HashSet<i32> {
    defs.iter()
        .filter_map(|d| d.base.as_ref()?.cookable.as_ref())
        .filter(|c| c.can_be_cooked_at(t))
        .filter_map(|c| c.become_on_cooked.as_deref().and_then(|n| defs.by_name(n)))
        .map(|d| d.itemid)
        .collect()
}

/// port: BaseOven.IsOutputItem — a material output, or the fuel's byproduct.
#[crate::probe::hit]
pub fn is_output_item(world: &mut World, f: &OvenFields, item: &Item) -> bool {
    let t = cooking_temperature(f);
    let key = t.to_bits();
    if !world.get_resource_or_init::<OutputCache>().0.contains_key(&key) {
        let set = material_outputs(world.resource::<ItemDefinitions>(), t);
        world.resource_mut::<OutputCache>().0.insert(key, set);
    }
    if world.resource::<OutputCache>().0[&key].contains(&item.itemid) {
        return true;
    }
    let defs = world.resource::<ItemDefinitions>();
    let byproduct = f
        .fuel_type
        .as_deref()
        .and_then(|n| defs.by_name(n))
        .and_then(|d| d.base.as_ref()?.burnable.as_ref()?.byproduct_item.clone())
        .and_then(|n| defs.by_name(&n).map(|d| d.itemid));
    byproduct == Some(item.itemid)
}

/// port: BaseOven.GetAllowedSlots — `(min, max)` inclusive.
#[crate::probe::hit]
pub fn allowed_slots(world: &mut World, f: &OvenFields, item: &Item) -> Option<(i32, i32)> {
    let (input, output, end) = ranges(f);
    if is_burnable(world.resource::<ItemDefinitions>(), f, item) {
        return Some((0, f.fuel_slots - 1));
    }
    if is_output_item(world, f, item) {
        return Some((output, end - 1));
    }
    is_material_input(world.resource::<ItemDefinitions>(), f, item).then_some((input, output - 1))
}

/// port: BaseOven.ItemFilter — never slot -1; outputs refused from players; within the item's
/// allowed slots.
#[crate::probe::hit]
pub fn item_filter(world: &mut World, f: &OvenFields, item: &Item, slot: i32, by_player: bool) -> bool {
    if slot == -1 || (by_player && is_output_item(world, f, item)) {
        return false;
    }
    allowed_slots(world, f, item).is_some_and(|(lo, hi)| slot >= lo && slot <= hi)
}

/// port: BaseOven.GetIdealSlot — the first empty or stackable slot of the allowed range; -1.
#[crate::probe::hit]
pub fn ideal_slot(world: &mut World, f: &OvenFields, c: &ItemContainer, item: &Item) -> i32 {
    let Some((lo, hi)) = allowed_slots(world, f, item) else {
        return -1;
    };
    (lo..=hi)
        .find(|&i| match c.slot(i) {
            None => true,
            Some(j) => can_stack(&c.items[j], item) && c.items[j].amount < c.max_stackable(&c.items[j]),
        })
        .unwrap_or(-1)
}

/// port: Item.CanStack (what an oven's items can differ in: id, uid, skin, full condition).
#[crate::probe::hit]
pub fn can_stack(a: &Item, b: &Item) -> bool {
    let full = |i: &Item| i.condition.is_none_or(|(c, m)| c == m);
    a.uid != b.uid
        && a.stackable > 1
        && b.stackable > 1
        && a.itemid == b.itemid
        && a.skin == b.skin
        && full(a)
        && full(b)
}

pub fn is_on(world: &World, e: Entity) -> bool {
    flags::has(world, e, ON)
}

fn container(world: &World, e: Entity) -> Option<&ItemContainer> {
    world.get::<LootInventory>(e).map(|c| &c.0)
}

/// port: BaseOven.FindBurnable — the first burnable in `itemList` order.
#[crate::probe::hit]
pub fn find_burnable(world: &World, e: Entity, f: &OvenFields) -> Option<u64> {
    let defs = world.resource::<ItemDefinitions>();
    container(world, e)?
        .items
        .iter()
        .find(|i| is_burnable(defs, f, i))
        .map(|i| i.uid)
}

/// port: BaseOven.UpdateIsCooking — `Reserved10` = on with input items; `SendNetworkUpdate_Flags`
/// every time.
#[crate::probe::hit]
pub fn update_is_cooking(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else {
        return;
    };
    let (input, output, _) = ranges(&f);
    let has_input = container(world, e)
        .is_some_and(|c| c.items.iter().any(|i| i.position >= input && i.position < output));
    let on = is_on(world, e) && has_input;
    flags::set_local(world, e, RESERVED10, on);
    let fl = flags::get(world, e);
    crate::guns::broadcast::send_flags(world, e, fl);
}

/// port: BaseOven.StartCooking — with a burnable: the container at the cooking temperature,
/// into the cook queue (`lastCookUpdate = 0`), `On` (SendNetworkUpdate), `UpdateIsCooking`.
#[crate::probe::hit]
pub fn start_cooking(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else {
        return;
    };
    if find_burnable(world, e, &f).is_none() {
        return;
    }
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.temperature = cooking_temperature(&f);
    }
    let now = world.resource::<SimTime>().seconds();
    world.entity_mut(e).insert(Oven {
        queued: true,
        last_cook: now,
    });
    flags::set(world, e, ON, true);
    update_is_cooking(world, e);
}

/// port: BaseOven.StopCooking — 15° again, every item's OnFire (else Cooking) cleared, out of
/// the queue, `On`/`Reserved10` off (`SendNetworkUpdate_Flags` when changed).
#[crate::probe::hit]
pub fn stop_cooking(world: &mut World, e: Entity) {
    let mut cleared = false;
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.temperature = 15.0;
        for i in c.0.items.iter_mut() {
            let had = i.flags;
            if i.has_flag(ITEM_ON_FIRE) {
                i.flags &= !ITEM_ON_FIRE;
            } else if i.has_flag(ITEM_COOKING) {
                i.flags &= !ITEM_COOKING;
            }
            cleared |= had != i.flags;
        }
    }
    if cleared {
        super::cook::touch(world, e);
    }
    if let Some(mut o) = world.get_mut::<Oven>(e) {
        o.queued = false;
    }
    let a = flags::set_local(world, e, ON, false);
    let b = flags::set_local(world, e, RESERVED10, false);
    if a || b {
        let fl = flags::get(world, e);
        crate::guns::broadcast::send_flags(world, e, fl);
    }
    super::cook::mark_looters(world, e);
}

/// port: BaseOven.SVSwitch (guard `MaxDistance(3)`) — `Bit on`; a lock without permission
/// toasts "Container locked".
#[crate::probe::hit]
pub fn sv_switch(world: &mut World, player: Entity, e: Entity, on: bool) {
    if on == is_on(world, e) {
        return;
    }
    if !super::lock::entity_lock_permission(world, e, player) {
        return super::toast(world, player, 5, CONTAINER_LOCKED);
    }
    let needs = world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.fields.base.needs_building_privilege_to_use);
    if needs && !crate::privilege::lookup::can_build(world, player) {
        return;
    }
    if on {
        start_cooking(world, e);
    } else {
        stop_cooking(world, e);
    }
}

/// port: BaseOven.ServerInit + OnInventoryFirstCreated + PostServerLoad — capacity
/// `fuel + input + output`; a new oven gets its `startupContents`; a restored lit one cooks.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity, restored: bool) {
    let Some(f) = fields(world, e) else {
        return;
    };
    world.entity_mut(e).insert(Oven::default());
    let (_, _, end) = ranges(&f);
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.capacity = end;
    }
    if !restored {
        for (name, amount) in &f.startup_contents {
            let id = world.resource::<ItemDefinitions>().by_name(name).map(|d| d.itemid);
            if let Some(item) = id.and_then(|id| crate::gather::give::create(world, id, *amount as i32)) {
                // A startup item that does not fit is lost, as `MoveToContainer`'s false.
                let _ = super::cook::move_into(world, e, &f, item, -1, false);
            }
        }
    } else if is_on(world, e) {
        start_cooking(world, e);
    }
}

/// port: BaseOven.Save — `baseOven {cookSpeed}` for the network only (visual food items: TODO).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, for_disk: bool, msg: &mut ProtoEntity) {
    if for_disk {
        msg.base_oven = None;
    } else if let Some(f) = fields(world, e) {
        msg.base_oven = Some(Box::new(ProtoOven {
            cook_speed: f.smelt_speed as f32,
            cooking_items: Vec::new(),
        }));
    }
}

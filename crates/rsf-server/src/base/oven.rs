//! `BaseOven` (campfire, furnaces, BBQ, refinery, Stove, Composter, ElectricOven) on
//! `rsf_deploy::ovens` (`oven_model`): the state component, item rules, on/off (`SVSwitch`),
//! ServerInit/PostServerLoad and the snapshot. The cook loop is `cook`.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_deploy::ovens::{self, CookingItem, CookInfo, OvenItem};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseOven as ProtoOven, BaseOvenCookingItem, Entity as ProtoEntity, SimpleUID};

use super::oven_model::{info, item_of, with_model};
use crate::item::Item;
use crate::truth::base_fields::OvenFields;
use crate::truth::{ItemDefinitions, Prefabs};

pub const SV_SWITCH: u32 = 4_167_839_872;
/// `Item.Flag.OnFire` / `Cooking`.
pub const ITEM_ON_FIRE: i32 = ovens::item_flags::ON_FIRE;
pub const ITEM_COOKING: i32 = ovens::item_flags::COOKING;
const CONTAINER_LOCKED: (&str, &str) = ("error_containerlocked", "Container locked");

/// An oven's state beside its container: cook-queue membership, the two `TimeSince` stamps,
/// visual food, ElectricOven's IO child, and the items `Item.Remove` queued (at their
/// `itemList` index) until the heartbeat's DoRemoves. Despawn drops it and `Registered`
/// (BaseOven.DoServerDestroy's `cookQueue` / SplashableGrid removal).
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Oven {
    pub queued: bool,
    pub last_cook: f32,
    pub last_cook_visuals: f32,
    pub cooking_items: Vec<CookingItem>,
    pub spawned_io: u64,
    pub removed: Vec<(usize, OvenItem)>,
}

pub fn fields(world: &World, e: Entity) -> Option<OvenFields> {
    let n = world.get::<crate::entity::Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.fields.base.oven.clone()
}

pub fn is_on(world: &World, e: Entity) -> bool {
    crate::entity::flags_port::is_on(world, e)
}

/// port: BaseOven.BuildMaterialOutputCache's set for one temperature: everything cookable (or
/// compostable) at it turns into.
#[derive(Resource, Debug, Default)]
pub struct OutputCache(HashMap<u32, HashSet<i32>>);

/// port: BaseOven.IsMaterialOutput's cache lookup.
#[crate::probe::hit]
pub fn is_material_output(world: &mut World, t: f32, itemid: i32) -> bool {
    let key = t.to_bits();
    if !world.get_resource_or_init::<OutputCache>().0.contains_key(&key) {
        let defs = world.resource::<ItemDefinitions>();
        let cooks = |c: &CookInfo| c.can_be_cooked_at(t);
        let set: HashSet<i32> = defs
            .iter()
            .filter_map(|d| info(defs, d.itemid))
            .flat_map(|i| [i.cookable, i.compostable])
            .flatten()
            .filter(cooks)
            .filter_map(|c| c.become_on_cooked)
            .collect();
        world.resource_mut::<OutputCache>().0.insert(key, set);
    }
    world.resource::<OutputCache>().0[&key].contains(&itemid)
}

/// port: BaseOven.ItemFilter of `item` into `slot` (`player`: moved by a player).
#[crate::probe::hit]
pub fn item_filter(world: &mut World, e: Entity, item: &Item, slot: i32, player: Option<u64>) -> bool {
    with_model(world, e, |env, o| ovens::item_filter(env, o, player, &item_of(item), slot)).unwrap_or(false)
}

/// port: BaseOven.StartCooking
#[crate::probe::hit]
pub fn start_cooking(world: &mut World, e: Entity) {
    with_model(world, e, |env, o| ovens::start_cooking(env, o));
}

/// port: BaseOven.StopCooking
#[crate::probe::hit]
pub fn stop_cooking(world: &mut World, e: Entity) {
    with_model(world, e, |env, o| ovens::stop_cooking(env, o));
}

/// port: BaseOven.SVSwitch (guard `MaxDistance(3)`) — `Bit on`; a lock without permission
/// toasts "Container locked"; `needsBuildingPrivilegeToUse` needs `CanBuild`. Harmony patches run
/// around it (`plugins::route_entity`).
#[crate::probe::hit]
pub fn sv_switch(world: &mut World, player: Entity, e: Entity, on: bool) {
    crate::plugins::route_entity::sv_switch(world, e, player, on, |w| sv_switch_unrouted(w, player, e, on));
}

/// [`sv_switch`] without Harmony routing.
pub fn sv_switch_unrouted(world: &mut World, player: Entity, e: Entity, on: bool) {
    if crate::plugins::action_hooks::oven_toggle(world, e, player) || on == is_on(world, e) {
        return;
    }
    if !super::lock::entity_lock_permission(world, e, player) {
        return super::toast(world, player, 5, CONTAINER_LOCKED);
    }
    let needs = crate::deployable::ctx::prefab(world, e).is_some_and(|p| p.fields.base.needs_building_privilege_to_use);
    if needs && !crate::privilege::lookup::can_build(world, player) {
        return;
    }
    if on {
        start_cooking(world, e);
    } else {
        stop_cooking(world, e);
    }
}

/// port: BaseOven.ServerInit — capacity
/// `fuel + input + output`; a new oven gets its `startupContents`; a restored one its
/// [`post_server_load`].
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity, restored: bool) {
    let Some(f) = fields(world, e) else {
        return;
    };
    world.entity_mut(e).insert(Oven::default());
    if let Some(mut c) = world.get_mut::<crate::loot::LootInventory>(e) {
        c.0.capacity = f.fuel_slots + f.input_slots + f.output_slots;
    }
    if !restored {
        on_inventory_first_created(world, e);
        return;
    }
    electric_load(world, e);
    post_server_load(world, e);
}

/// port: BaseOven.OnInventoryFirstCreated — each `startupContents` item into the oven.
#[crate::probe::hit]
pub fn on_inventory_first_created(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else {
        return;
    };
    for (name, amount) in &f.startup_contents {
        let id = world.resource::<ItemDefinitions>().by_name(name).map(|d| d.itemid);
        if let Some(item) = id.and_then(|id| crate::item_create::create(world, id, crate::math::cast::f32_i32(*amount))) {
            // A startup item that does not fit is lost, as `MoveToContainer`'s false.
            let _ = super::oven_items::move_into(world, e, item, -1, None);
        }
    }
}

/// port: BaseOven.PostServerLoad — the auto state, and cooking if it was on (the splash grid's
/// `RegisterEntity` is `io::splash_targets::post_server_load`'s).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    with_model(world, e, |env, o| {
        if ovens::automatically_start_cooking(env, o) {
            ovens::update_auto_state(env, o);
        }
        if o.is_on() {
            ovens::start_cooking(env, o);
        }
    });
}

/// port: BaseOven.Save — `baseOven {cookSpeed, cookingItems}` for the network only.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, for_disk: bool, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<Oven>(e) else { return };
    if super::oven_model::kind(world, e) == ovens::Kind::Electric {
        electric_save(s, msg);
    }
    if for_disk {
        msg.base_oven = None;
        return;
    }
    let Some(f) = fields(world, e) else { return };
    let cooking_items = if f.visual_food { save_visual_food(s) } else { Vec::new() };
    msg.base_oven = Some(Box::new(ProtoOven { cook_speed: f.smelt_speed as f32, cooking_items }));
}

/// port: BaseOven.SaveVisualFood
#[crate::probe::hit]
fn save_visual_food(s: &Oven) -> Vec<BaseOvenCookingItem> {
    s.cooking_items
        .iter()
        .map(|c| BaseOvenCookingItem {
            item_id: c.itemid,
            slot_index: c.slot_index,
            initial_stack_size: c.initial_stack,
            cooking_progress: c.progress,
        })
        .collect()
}

/// port: ElectricOven.Save — `simpleUID` = its IO child, disk too.
#[crate::probe::hit]
fn electric_save(s: &Oven, msg: &mut ProtoEntity) {
    msg.simple_uid = Some(Box::new(SimpleUID { uid: NetworkableId(s.spawned_io) }));
}

/// port: ElectricOven.Load — the saved `simpleUID`.
#[crate::probe::hit]
fn electric_load(world: &mut World, e: Entity) {
    if super::oven_model::kind(world, e) != ovens::Kind::Electric {
        return;
    }
    let uid = world.get::<crate::persist::load::SavedRecord>(e).and_then(|r| r.0.simple_uid.as_ref().map(|u| u.uid.0));
    if let (Some(uid), Some(mut s)) = (uid, world.get_mut::<Oven>(e)) {
        s.spawned_io = uid;
    }
}

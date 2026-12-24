//! The server side of `rsf_deploy::ovens` (docs/server/BASE.md § Ovens): an oven's model from its
//! prefab fields, flags, `LootInventory` and [`Oven`] state, and back; the port's engine calls
//! (items, drops, Random, flags, the IO child's power) against the world.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::ovens::{self, ItemInfo, Kind, OvenDef, OvenEnv, OvenItem, Update};

pub use super::oven_info::info;
use super::flags;
use super::oven::{Oven, fields};
use super::oven_items::{mark_looters, touch};
use crate::deployable::ctx;
use crate::entity::NetworkDirty;
use crate::farming::entity_of;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::sim::SimTime;
use crate::truth::ItemDefinitions;
use crate::truth::base_fields::OvenFields;

const TEMPERATURES: [&str; 6] = ["Normal", "Warming", "Cooking", "Smelting", "Fractioning", "Compost"];

pub fn kind(world: &World, e: Entity) -> Kind {
    match ctx::prefab(world, e) {
        Some(p) if p.is("Composter") => Kind::Composter,
        Some(p) if p.is("Stove") => Kind::Stove,
        Some(p) if p.is("ElectricOven") => Kind::Electric,
        _ => Kind::Base,
    }
}

pub fn def(world: &World, e: Entity, f: &OvenFields) -> OvenDef {
    let defs = world.resource::<ItemDefinitions>();
    OvenDef {
        kind: kind(world, e),
        temperature: TEMPERATURES.iter().position(|t| *t == f.temperature).unwrap_or(0) as i32,
        fuel_type: f.fuel_type.as_deref().and_then(|n| defs.by_name(n)).map(|d| d.itemid),
        smelt_speed: f.smelt_speed,
        fuel_slots: f.fuel_slots,
        input_slots: f.input_slots,
        output_slots: f.output_slots,
        allow_byproduct_creation: f.allow_byproduct_creation,
        has_open_flame: f.has_open_flame,
        visual_food: f.visual_food,
    }
}

pub fn item_of(i: &Item) -> OvenItem {
    OvenItem {
        uid: i.uid,
        itemid: i.itemid,
        amount: i.amount,
        position: i.position,
        flags: i.flags,
        fuel: i.fuel,
        cook_time_left: i.cook_time,
        skin: i.skin,
        damaged: i.condition.is_some_and(|(c, m)| c != m),
        removed: false,
    }
}

/// `e`'s oven now: its live items with the removed ones back at their list index.
pub fn model(world: &World, e: Entity) -> Option<ovens::Oven> {
    let s = world.get::<Oven>(e)?;
    let f = fields(world, e)?;
    let c = &world.get::<LootInventory>(e)?.0;
    let mut items: Vec<OvenItem> = c.items.iter().map(item_of).collect();
    for (at, it) in &s.removed {
        items.insert((*at).min(items.len()), it.clone());
    }
    Some(ovens::Oven {
        id: ctx::net_id(world, e),
        def: def(world, e, &f),
        flags: flags::get(world, e),
        temperature: c.temperature,
        capacity: c.capacity,
        items,
        queued: s.queued,
        last_cook: s.last_cook,
        last_cook_visuals: s.last_cook_visuals,
        cooking_items: s.cooking_items.clone(),
        spawned_io: s.spawned_io,
    })
}

fn store(world: &mut World, e: Entity, o: &ovens::Oven, created: &HashMap<u64, Item>) {
    let removed: Vec<(usize, OvenItem)> = o.items.iter().enumerate().filter(|(_, i)| i.removed).map(|(k, i)| (k, i.clone())).collect();
    if let Some(mut s) = world.get_mut::<Oven>(e) {
        s.queued = o.queued;
        s.last_cook = o.last_cook;
        s.last_cook_visuals = o.last_cook_visuals;
        s.cooking_items = o.cooking_items.clone();
        s.removed = removed;
    }
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let c = &mut inv.0;
    c.temperature = o.temperature;
    let mut old: HashMap<u64, Item> = c.items.drain(..).map(|i| (i.uid, i)).collect();
    for m in o.items.iter().filter(|i| !i.removed) {
        let Some(mut i) = old.remove(&m.uid).or_else(|| created.get(&m.uid).cloned()) else { continue };
        i.amount = m.amount;
        i.position = m.position;
        i.flags = m.flags;
        i.fuel = m.fuel;
        i.cook_time = m.cook_time_left;
        c.items.push(i);
    }
}

/// Runs `f` on `e`'s oven model and writes it back: removed items wait for the heartbeat's
/// DoRemoves, a `PauseCooking` invoke runs after `f` (no frame passes in between: it draws
/// nothing and the oven is paused before its next 0.5 s step), looters are told.
pub fn with_model<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut ovens::Oven) -> R) -> Option<R> {
    link_io(world, e);
    let mut o = model(world, e)?;
    let mut env = WorldEnv::new(world, e);
    let r = f(&mut env, &mut o);
    if std::mem::take(&mut env.pause) {
        ovens::pause_cooking(&mut env, &mut o);
    }
    let created = env.created;
    store(world, e, &o, &created);
    if o.items.iter().any(|i| i.removed) {
        crate::item::removes::queue_oven(world, e);
    }
    mark_looters(world, e);
    Some(r)
}

/// port: ElectricOven.ServerInit — fresh only (`children::spawn_for`): SpawnIOEnt's child is the
/// template's (spawned here when `spawn_for` hasn't), linked, then `SendChangedToRoot(forceUpdate:
/// true)`. A restored one keeps its saved uid ([`super::oven::server_init`]).
#[crate::probe::hit(vector = electric_server_init_vector)]
pub fn electric_server_init(world: &mut World, e: Entity) {
    if kind(world, e) != Kind::Electric || world.get::<Oven>(e).is_none_or(|s| s.spawned_io != 0) {
        return;
    }
    link_io(world, e);
    if world.get::<Oven>(e).is_some_and(|s| s.spawned_io == 0) {
        crate::children::spawn::spawn_class(world, e, "ElectricFurnaceIO");
        link_io(world, e);
    }
    let io = world.get::<Oven>(e).map_or(0, |s| s.spawned_io);
    if let Some(id) = entity_of(world, io).and_then(|c| crate::io::node_id(world, c)) {
        crate::io::with_io(world, |io| rsf_io::base::send_changed_to_root(io, id, true));
    }
}

/// Over the bench's mid-ServerInit save of a fresh spawn: the base chain's
/// `InitializeHealth(StartHealth())` first (live spawns: `combat::hurt::server_init`).
fn electric_server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    let start = prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)?.start_health).ok_or("no startHealth")?;
    crate::combat::hurt::server_init(world, e);
    crate::combat::hurt::set_health(world, e, start);
    electric_server_init(world, e);
    Ok(None)
}

/// port: ElectricOven.SpawnIOEnt's `spawnedIo` — the `ElectricFurnaceIO` child, once it exists.
#[crate::probe::hit]
fn link_io(world: &mut World, e: Entity) {
    if world.get::<Oven>(e).is_none_or(|s| s.spawned_io != 0) || kind(world, e) != Kind::Electric {
        return;
    }
    let io = crate::children::children_of(world, e)
        .into_iter()
        .find(|c| ctx::prefab(world, *c).is_some_and(|p| p.is("ElectricFurnaceIO")));
    if let Some(io) = io {
        let id = ctx::net_id(world, io);
        if let Some(mut s) = world.get_mut::<Oven>(e) {
            s.spawned_io = id;
        }
    }
}

/// The engine side of `OvenEnv` for oven `e`; `created` holds the items `create_item` made (or
/// a deposit brought) until the model is stored.
pub struct WorldEnv<'w> {
    pub world: &'w mut World,
    pub e: Entity,
    pub created: HashMap<u64, Item>,
    pause: bool,
}

impl<'w> WorldEnv<'w> {
    pub fn new(world: &'w mut World, e: Entity) -> Self {
        Self { world, e, created: HashMap::new(), pause: false }
    }
}

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        entity_of(self.world, player).is_some_and(|p| crate::privilege::lookup::can_build(self.world, p))
    }
}

impl OvenEnv for WorldEnv<'_> {
    fn item_info(&mut self, itemid: i32) -> Option<ItemInfo> {
        info(self.world.resource::<ItemDefinitions>(), itemid)
    }

    fn is_material_output(&mut self, temperature: f32, itemid: i32) -> bool {
        super::oven::is_material_output(self.world, temperature, itemid)
    }

    fn create_item(&mut self, itemid: i32, amount: i32) -> OvenItem {
        let Some(i) = crate::item_create::create(self.world, itemid, amount) else {
            return OvenItem { itemid, amount, ..Default::default() };
        };
        let m = item_of(&i);
        self.created.insert(i.uid, i);
        m
    }

    fn drop_item(&mut self, _oven: &ovens::Oven, item: OvenItem) {
        let Some(mut i) = self.created.remove(&item.uid) else { return };
        i.amount = item.amount;
        let (at, velocity) = crate::loot::drop_point(self.world, self.e);
        crate::entity::world_item::drop_moving(self.world, i, at.into(), velocity);
    }

    fn random_value(&mut self) -> f32 {
        crate::rand::value(self.world, "ItemModCookable.CycleCooking")
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, "BaseOven.ConsumeFuel", min, max)
    }

    fn now(&mut self) -> f32 {
        self.world.resource::<SimTime>().seconds()
    }

    fn is_powered(&mut self, io: u64) -> bool {
        entity_of(self.world, io).is_some_and(|x| flags::has(self.world, x, flags::RESERVED8))
    }

    fn invoke(&mut self, _oven: &ovens::Oven, method: &'static str, _delay: f32) {
        if method == "PauseCooking" {
            self.pause = true;
        }
    }

    fn fire_mod_cook(&mut self, _oven: &ovens::Oven, dt: f32) {
        if let Some(s) = super::slots::get_slot(self.world, self.e, super::slots::FIRE_MOD) {
            crate::io::purifier::cook(self.world, s, dt);
        }
    }

    fn stops_after_cook(&mut self, _oven: &ovens::Oven) -> bool {
        super::car_oven::stops_after_cook(self.world, self.e)
    }

    fn flags_changed(&mut self, o: &ovens::Oven, old: i32, update: Option<Update>) {
        let changed = old ^ o.flags;
        for bit in (0..32).map(|b| 1i32 << b).filter(|b| changed & b != 0) {
            flags::set_local(self.world, self.e, bit, o.flags & bit != 0);
        }
        match update {
            Some(Update::Full) => self.send_update(o),
            Some(Update::Flags) => self.send_flags(o),
            None => {}
        }
    }

    fn send_update(&mut self, _o: &ovens::Oven) {
        self.world.entity_mut(self.e).insert(NetworkDirty);
    }

    fn npc_fire(&mut self, _o: &ovens::Oven, on: bool) {
        match on {
            true => crate::animal::brain::fire::add(self.world, self.e),
            false => crate::animal::brain::fire::remove(self.world, self.e),
        }
    }

    fn send_flags(&mut self, _o: &ovens::Oven) {
        let fl = flags::get(self.world, self.e);
        crate::guns::broadcast::send_flags(self.world, self.e, fl);
    }

    fn dirty(&mut self, _o: &ovens::Oven) {
        touch(self.world, self.e);
    }

    fn on_fuel_consume(&mut self, _o: &ovens::Oven, fuel: &OvenItem) -> bool {
        let item = rsf_plugins::HookItem { item_id: fuel.itemid, amount: fuel.amount, skin: fuel.skin };
        crate::plugins::action_hooks::fuel_consume(self.world, self.e, fuel.uid, item)
    }

    fn on_find_burnable(&mut self, _o: &ovens::Oven) -> Option<u64> {
        crate::plugins::action_hooks::find_burnable(self.world, self.e)
    }

    fn route_can_run_with_no_fuel(&mut self, _o: &ovens::Oven, native: bool) -> bool {
        crate::plugins::route_entity::can_run_with_no_fuel(self.world, self.e, native)
    }

    fn splashable_deregister(&mut self, _o: &ovens::Oven) {
        self.world.entity_mut(self.e).remove::<crate::io::splash_targets::Registered>();
    }
}

/// BaseOven.CanRunWithNoFuel's body on `e`'s stored model (a query's original); none for no oven.
pub fn can_run_with_no_fuel_unrouted(world: &mut World, e: Entity) -> Option<bool> {
    let o = model(world, e)?;
    let mut env = WorldEnv::new(world, e);
    Some(ovens::can_run_with_no_fuel_unrouted(&mut env, &o))
}

//! `MiningQuarry` (monument quarries and pump jacks, the deployed pump jack) and its
//! `EngineSwitch`: diesel in the fuel storage child buys work, `ProcessResources` turns work into
//! the deposit's items in the hopper child. Static deposits only: a deployed extractor's
//! `ResourceDepositManager` deposit (and `SurveyCrater` clearing) is not ported (TODO), so it burns
//! fuel and produces nothing. Docs: docs/server/GATHER.md § Quarries.

mod deposit;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, MiningQuarry as ProtoQuarry, ResourceExtractor};

use super::Handler;
use super::ctx::{self, Rpc};
use crate::base::flags::ON;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Disk;
use crate::item::container::Accept;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;
use crate::truth::quarry::QuarryFields;
pub use deposit::Entry;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "EngineSwitch.StartEngine" => start_engine,
        "EngineSwitch.StopEngine" => stop_engine,
        _ => return None,
    })
}

/// A quarry's state: `pendingWork`, `staticType`, the linked deposit and its three children.
#[derive(Component, Debug, Clone, Default)]
pub struct Quarry {
    pub pending_work: f32,
    pub static_type: i32,
    pub deposit: Option<Vec<Entry>>,
    pub engine_switch: Option<Entity>,
    pub hopper: Option<Entity>,
    pub fuel_storage: Option<Entity>,
}

pub fn fields(world: &World, e: Entity) -> Option<QuarryFields> {
    ctx::prefab(world, e)?.fields.base.quarry.clone()
}

/// port: MiningQuarry.ServerInit (before `SpawnChildEntities`) — a static quarry's fixed deposit.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let saved = world.get::<Disk>(e).and_then(|d| d.0.mining_quarry.as_deref().map(|q| q.static_type));
    let mut q = Quarry { static_type: saved.unwrap_or(f.static_type), ..Quarry::default() };
    if f.is_static {
        q.deposit = Some(deposit::static_deposit(world.resource::<ItemDefinitions>(), q.static_type));
    }
    world.entity_mut(e).insert(q);
}

/// port: MiningQuarry.ServerInit (after `SpawnChildEntities`) — finds the three children, sets the
/// switch's `On` from the quarry's (SendNetworkUpdate) and gives the fuel storage
/// `CanAcceptItem` (diesel only); then, for a loaded quarry, MiningQuarry.Load's contents.
#[crate::probe::hit]
pub fn children_spawned(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let kids = crate::children::children_of(world, e);
    let find = |world: &World, path: &str| {
        kids.iter().copied().find(|&c| ctx::prefab(world, c).is_some_and(|p| p.path.eq_ignore_ascii_case(path)))
    };
    let (switch, hopper, fuel) = (find(world, &f.engine_switch), find(world, &f.hopper), find(world, &f.fuel_storage));
    {
        let Some(mut q) = world.get_mut::<Quarry>(e) else { return };
        (q.engine_switch, q.hopper, q.fuel_storage) = (switch, hopper, fuel);
    }
    let on = ctx::has(world, e, ON);
    if let Some(s) = switch {
        ctx::set(world, s, ON, on);
    }
    let diesel = world.resource::<ItemDefinitions>().by_name("diesel_barrel").map(|d| d.itemid);
    if let (Some(c), Some(id)) = (fuel, diesel)
        && let Some(mut inv) = world.get_mut::<LootInventory>(c)
    {
        inv.0.whitelist = vec![id];
    }
    load(world, e);
}

/// port: MiningQuarry.Load (fromDisk) — the children's contents from `miningQuarry.extractor`.
#[crate::probe::hit]
fn load(world: &mut World, e: Entity) {
    let Some(x) = world.entity_mut(e).take::<Disk>().and_then(|d| d.0.mining_quarry?.extractor) else {
        return;
    };
    let Some(q) = world.get::<Quarry>(e).cloned() else { return };
    let (Some(fuel), Some(hopper)) = (q.fuel_storage, q.hopper) else { return };
    for (c, p) in [(fuel, x.fuel_contents), (hopper, x.output_contents)] {
        let Some(p) = p else { continue };
        let mut loaded = crate::persist::rehydrate::container(world, &p, Accept::Any);
        if let Some(mut inv) = world.get_mut::<LootInventory>(c) {
            loaded.whitelist = std::mem::take(&mut inv.0.whitelist);
            inv.0 = loaded;
        }
    }
}

/// port: MiningQuarry.PostServerLoad — `EngineSwitch(HasFlag(On))` (the deposit is ServerInit's).
/// Not in a replayed window (a running server's snapshot): a running engine there keeps its flag
/// but no `ProcessResources` phase (TODO pin it).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    let mut qs: Vec<(u64, Entity)> = world.query_filtered::<(Entity, &crate::entity::Networkable), With<Quarry>>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    qs.sort_unstable();
    for (_, e) in qs {
        let on = ctx::has(world, e, ON);
        engine_switch(world, e, on);
    }
}

/// port: MiningQuarry.SetOn — `On` on the quarry and its switch (both SendNetworkUpdate), the
/// `ProcessResources` repeat started or cancelled.
#[crate::probe::hit]
fn set_on(world: &mut World, e: Entity, on: bool) {
    ctx::set_local(world, e, ON, on);
    ctx::update(world, e);
    if let Some(s) = world.get::<Quarry>(e).and_then(|q| q.engine_switch) {
        ctx::set_local(world, s, ON, on);
        ctx::update(world, s);
    }
    let rate = fields(world, e).map_or(5.0, |f| f.process_rate);
    if on {
        crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::ProcessResources, rate);
    } else {
        crate::entity::invoke::cancel(world, e, crate::entity::invoke::Invoke::ProcessResources);
    }
}

/// port: MiningQuarry.EngineSwitch
#[crate::probe::hit]
pub fn engine_switch(world: &mut World, e: Entity, on: bool) {
    let on = on && fuel_check(world, e);
    set_on(world, e, on);
}

/// port: EngineSwitch.StartEngine (guard `MaxDistance(3)`) — its parent quarry's `EngineSwitch(true)`.
#[crate::probe::hit]
fn start_engine(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    switch_rpc(world, rpc, true)
}

/// port: EngineSwitch.StopEngine (guard `MaxDistance(3)`)
#[crate::probe::hit]
fn stop_engine(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    switch_rpc(world, rpc, false)
}

fn switch_rpc(world: &mut World, rpc: &Rpc, on: bool) -> Result<(), RpcError> {
    match crate::children::parent_of(world, rpc.target).filter(|&p| world.get::<Quarry>(p).is_some()) {
        Some(q) => engine_switch(world, q, on),
        None => rpc.reject("parent is not a MiningQuarry"),
    }
    Ok(())
}

/// port: MiningQuarry.FuelCheck — pending work left, else one `diesel_barrel` (the fuel
/// storage's first) used for `workPerFuel`.
#[crate::probe::hit]
pub fn fuel_check(world: &mut World, e: Entity) -> bool {
    let Some(q) = world.get::<Quarry>(e).cloned() else { return false };
    if q.pending_work > 0.0 {
        return true;
    }
    let per_fuel = fields(world, e).map_or(1000.0, |f| f.work_per_fuel);
    let diesel = world.resource::<ItemDefinitions>().by_name("diesel_barrel").map(|d| d.itemid);
    let Some(mut inv) = q.fuel_storage.and_then(|c| world.get_mut::<LootInventory>(c)) else { return false };
    let Some(i) = inv.0.items.iter().position(|it| Some(it.itemid) == diesel && it.amount >= 1) else {
        return false;
    };
    // Item.Remove's DoRemoves delay is not modelled: a spent barrel leaves at once.
    if crate::item::take::use_item(&mut inv.0.items[i], 1) {
        inv.0.items.remove(i);
    }
    inv.0.dirty = true;
    if let Some(mut q) = world.get_mut::<Quarry>(e) {
        q.pending_work += per_fuel;
    }
    true
}

/// port: MiningQuarry.ProcessResources — `workToAdd` of the pending work onto every extractable
/// entry; each whole `workNeeded` crossed is one item into the hopper. An item the hopper refuses
/// is removed and the engine stops. Softcore's gather rate is not modelled.
#[crate::probe::hit]
pub fn process_resources(world: &mut World, e: Entity) {
    let Some(q) = world.get::<Quarry>(e).cloned() else { return };
    let (Some(deposit), Some(hopper)) = (q.deposit, q.hopper) else { return };
    let Some(f) = fields(world, e) else { return };
    if !fuel_check(world, e) {
        set_on(world, e, false);
    }
    let pending = world.get::<Quarry>(e).map_or(0.0, |q| q.pending_work);
    let work = f.work_to_add.min(pending);
    let (deposit, made) = deposit::add_work(deposit, work, f.can_extract_liquid, f.can_extract_solid);
    if let Some(mut q) = world.get_mut::<Quarry>(e) {
        q.pending_work -= work;
        q.deposit = Some(deposit);
    }
    for (itemid, n) in made {
        let Some(item) = crate::item_create::create(world, itemid, n) else { continue };
        let Some(LootInventory(mut c)) = world.entity_mut(hopper).take::<LootInventory>() else { return };
        let moved = crate::loot::move_or_remove(world, &mut c, item);
        world.entity_mut(hopper).insert(LootInventory(c));
        if !moved {
            set_on(world, e, false);
        }
    }
}

/// port: MiningQuarry.Save (disk) — `miningQuarry {extractor {fuelContents, outputContents}, staticType}`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(q) = world.get::<Quarry>(e) else { return };
    let (Some(fuel), Some(hopper)) = (q.fuel_storage, q.hopper) else { return };
    if !info.for_disk {
        return;
    }
    let contents = |c: Entity| world.get::<LootInventory>(c).map(|i| Box::new(crate::item::save::save_container(&i.0)));
    msg.mining_quarry = Some(Box::new(ProtoQuarry {
        extractor: Some(Box::new(ResourceExtractor { fuel_contents: contents(fuel), output_contents: contents(hopper) })),
        static_type: q.static_type,
    }));
}

//! `MiningQuarry` (monument quarries and pump jacks, the deployed quarry and pump jack) and its
//! `EngineSwitch`: diesel in the fuel storage child buys work, `ProcessResources` turns work into
//! the deposit's items in the hopper child (rsf-deploy `quarry`). A static quarry owns its fixed
//! table; a deployed one shares its 20 m cell's `ResourceDepositManager` deposit. Docs:
//! docs/server/GATHER.md § Quarries.

pub(crate) mod deposit;
pub mod scenario;
pub mod survey;
mod tick;
mod watch;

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
pub use deposit::{LayerEnv, Linked, ResourceDeposits, get_or_create, salt};
pub use rsf_deploy::quarry::{Deposit, Entry};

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
    pub deposit: Option<Linked>,
    pub engine_switch: Option<Entity>,
    pub hopper: Option<Entity>,
    pub fuel_storage: Option<Entity>,
}

pub fn fields(world: &World, e: Entity) -> Option<QuarryFields> {
    ctx::prefab(world, e)?.fields.base.quarry.clone()
}

/// The deposit a quarry reads (a copy; `None` when unlinked).
pub fn deposit_of(world: &World, e: Entity) -> Option<Deposit> {
    match world.get::<Quarry>(e)?.deposit.as_ref()? {
        Linked::Own(d) => Some(d.clone()),
        Linked::Cell(c) => world.get_resource::<ResourceDeposits>()?.0.get(c).cloned(),
    }
}

/// port: MiningQuarry.ServerInit (before `SpawnChildEntities`) — after BaseResourceExtractor's
/// crater clearing, a static quarry's fixed deposit, else its cell's (`GetOrCreate`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let Some(pos) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    clear_craters(world, pos);
    let saved = world.get::<Disk>(e).and_then(|d| d.0.mining_quarry.as_deref().map(|q| q.static_type));
    let static_type = saved.unwrap_or(f.static_type);
    let deposit = if f.is_static {
        Linked::Own(deposit::static_deposit(world, static_type))
    } else {
        Linked::Cell(get_or_create(world, [pos.x, pos.y, pos.z]))
    };
    world.entity_mut(e).insert(Quarry { static_type, deposit: Some(deposit), ..Quarry::default() });
}

/// port: BaseResourceExtractor.ServerInit — every `SurveyCrater` within 3 m (Vis.Entities, layer
/// Default) killed.
#[crate::probe::hit]
fn clear_craters(world: &mut World, pos: crate::math::Vec3) {
    let near = crate::weapons::explosive::radius::vis_entities(world, rsf_physics::v3(pos.x, pos.y, pos.z), 3.0, 1);
    for c in near {
        if ctx::prefab(world, c).is_some_and(|p| p.type_name == "SurveyCrater") {
            crate::entity::kill::kill(world, c);
        }
    }
}

/// port: MiningQuarry.UpdateStaticDeposit — a static quarry's table redrawn for its `staticType`
/// (work counters back to 0).
#[crate::probe::hit]
pub fn update_static_deposit(world: &mut World, e: Entity) {
    if !fields(world, e).is_some_and(|f| f.is_static) {
        return;
    }
    let Some(t) = world.get::<Quarry>(e).map(|q| q.static_type) else { return };
    let d = deposit::static_deposit(world, t);
    if let Some(mut q) = world.get_mut::<Quarry>(e) {
        q.deposit = Some(Linked::Own(d));
    }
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

/// port: MiningQuarry.PostServerLoad — `EngineSwitch(HasFlag(On))` (UpdateStaticDeposit after it
/// redraws what ServerInit drew). Not in a replayed window (a running server's snapshot): a
/// running engine there keeps its flag but no `ProcessResources` phase (TODO pin it).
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
        crate::entity::invoke::schedule_repeating(world, e, crate::entity::invoke::Invoke::ProcessResources, rate);
    } else {
        crate::entity::invoke::cancel(world, e, crate::entity::invoke::Invoke::ProcessResources);
    }
}

/// port: MiningQuarry.EngineSwitch
#[crate::probe::hit]
pub fn engine_switch(world: &mut World, e: Entity, is_on: bool) {
    let on = is_on && fuel_check(world, e);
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
        Some(q) if crate::plugins::device_hooks::pair(world, rsf_plugins::Hook::OnQuarryToggle, q, rpc.player) => {}
        Some(q) => engine_switch(world, q, on),
        None => rpc.reject("parent is not a MiningQuarry"),
    }
    Ok(())
}

/// port: MiningQuarry.FuelCheck (rsf-deploy `quarry::fuel_check`).
#[crate::probe::hit]
pub fn fuel_check(world: &mut World, e: Entity) -> bool {
    let (Some(def), Some(mut pending)) = (tick::def(world, e), world.get::<Quarry>(e).map(|q| q.pending_work)) else { return false };
    let id = ctx::net_id(world, e);
    let ok = rsf_deploy::quarry::fuel_check(&mut tick::WorldQuarry { world, e }, id, &def, &mut pending);
    if let Some(mut q) = world.get_mut::<Quarry>(e) {
        q.pending_work = pending;
    }
    ok
}

/// port: MiningQuarry.ProcessResources (rsf-deploy `quarry::process_resources`); no hopper or
/// deposit: nothing.
#[crate::probe::hit]
pub fn process_resources(world: &mut World, e: Entity) {
    let Some(mut q) = world.get::<Quarry>(e).cloned() else { return };
    let (Some(mut linked), Some(_), Some(def)) = (q.deposit.take(), q.hopper, tick::def(world, e)) else { return };
    let Some(mut d) = deposit::take(world, &mut linked) else { return };
    let id = ctx::net_id(world, e);
    let mut pending = q.pending_work;
    rsf_deploy::quarry::process_resources(&mut tick::WorldQuarry { world, e }, id, &def, &mut pending, Some(&mut d));
    deposit::put(world, &mut linked, d);
    if let Some(mut q) = world.get_mut::<Quarry>(e) {
        q.pending_work = pending;
        q.deposit = Some(linked);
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

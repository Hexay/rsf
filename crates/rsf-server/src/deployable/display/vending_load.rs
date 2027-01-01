//! A vending machine's life: `ServerInit` (its inventory, the model, the NPC invokes), `Load`
//! (orders, stats, sales data), `PostServerLoad`, and the NPC invokes' runs (install, refill,
//! the dynamic-pricing hour check).

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{self as vend, Machine, Npc, PricingConfig, era, flags::RESERVED10};

use super::vending::Vending;
use super::vending_defs::{self, NpcDef, VendingDefs};
use super::vending_env::with_machine;
use super::vending_save::{order_of, purchase_of, sales_of};
use super::{Timer, timer};
use crate::deployable::ctx;
use crate::deployable::rentable::machine;
use crate::entity::invoke::{self, Invoke};
use crate::entity::invoke_lockstep;
use crate::entity::saved::Restored;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::loot::LootInventory;

/// The machine's `inventory` (`ContainerIOEntity.CreateInventory`, or a loaded record's
/// `storageBox`): its prefab's `numSlots`, 128 where an NPC machine's is 0 (`InstallFromVendingOrders`).
fn create_inventory(world: &mut World, e: Entity, npc: bool) {
    let loading = world.get::<crate::persist::load::SavedRecord>(e).is_some();
    if world.get::<LootInventory>(e).is_some() {
        return;
    }
    let num_slots = ctx::prefab(world, e).and_then(|p| i32::try_from(p.io.as_ref()?.get("numSlots")?.as_i64()?).ok()).filter(|&n| n != 0);
    let slots = num_slots.unwrap_or(if npc { 128 } else { 30 });
    let record = world.get::<crate::persist::load::SavedRecord>(e);
    let stored = record.and_then(|r| r.0.storage_box.as_deref()?.contents.as_deref().cloned());
    let c = match stored {
        Some(p) => {
            let mut c = crate::persist::rehydrate::container(world, &p, Accept::Any);
            c.capacity = slots;
            c
        }
        // PreServerLoad's CreateInventory(giveUID: false).
        None if loading => ItemContainer::server_initialize(0, slots, 0, 0, Accept::Any),
        None => {
            let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
            let mut c = ItemContainer::server_initialize(uid, slots, 0, 0, Accept::Any);
            // vendingmachine.deployed's allowedContents -1 (entities.json); NPC prefabs' 0 → Generic
            if !npc {
                c.allowed_contents = -1;
            }
            c
        }
    };
    world.entity_mut(e).insert(LootInventory(c));
}

/// `in_deep_sea`: DynamicPricingServerInit's `DeepSeaManager.IsInsideDeepSea(this)` bypass.
fn npc_model(def: &NpcDef, in_deep_sea: bool) -> Npc {
    let cfg = PricingConfig::default();
    Npc {
        time_to_next_sales_update: vend::interval_seconds(&cfg),
        bypass_dynamic_pricing: def.bypass_dynamic_pricing || in_deep_sea,
        starting_stock: def.starting_stock,
        orders: def.orders.clone(),
        alternatives: def.alternatives.clone(),
        cfg,
        ..Default::default()
    }
}

/// Every NPC machine's `skinID` (NPCVendingMachine.ServerInit).
fn npc_skin(world: &mut World, e: Entity, npc: bool) {
    if !npc {
        return;
    }
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(b) = r.0.base_entity.as_mut()
    {
        b.skinid = NPC_SKIN;
    }
}

const NPC_SKIN: u64 = 861_142_659;

/// `NPCVendingMachine.RefillTime` of `e`'s prefab.
pub fn refill_time(world: &World, prefab: u32) -> Option<f32> {
    world.get_resource::<VendingDefs>()?.by_prefab.get(&prefab).map(|d| d.refill_time)
}

/// port: VendingMachine.ServerInit (+ Load fromDisk) — the inventory,
/// `InstallDefaultSellOrders`, then a loaded record's orders, name, stats and sales data;
/// `Reserved10` off, the stock refresh and (machines without a template marker) the map marker.
/// port: NPCVendingMachine.ServerInit
/// NPC machines: `InstallFromVendingOrders` in 1 s, `Refill` and `HourCheck` invokes.
/// InvisibleVendingMachine's own: `CheckSellOrderRefresh` of a `canRefreshOrders` one.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "VendingMachine") || world.get::<Vending>(e).is_some() {
        return;
    }
    let npc = ctx::is(world, e, "NPCVendingMachine");
    create_inventory(world, e, npc);
    let restored = world.get::<Restored>(e).and_then(|r| r.0.vending_machine.as_deref().cloned());
    let record = world.get::<crate::persist::load::SavedRecord>(e).map(|r| r.0.clone());
    let def = vending_defs::of(world, e);
    npc_skin(world, e, npc);
    let prefab_name = (npc && !def.shop_name.is_empty()).then(|| def.shop_name.clone());
    let mut m = Machine {
        id: ctx::net_id(world, e),
        restriction: if npc { era::VENDING } else { era::PLAYER },
        shop_name: restored.as_ref().and_then(|v| v.shop_name.clone()).or(prefab_name).unwrap_or_else(|| "A Shop".into()),
        has_marker_prefab: ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("mapMarkerPrefab")?.as_str()).is_some(),
        invisible: ctx::is(world, e, "InvisibleVendingMachine"),
        max_currency_volume: 1,
        // ShouldRecordStats
        history: (!npc || machine::is_shop_machine(world, e)).then(Default::default),
        npc: npc.then(|| npc_model(&def, crate::deep_sea::is_entity_inside_deep_sea(world, e))),
        ..Default::default()
    };
    if npc {
        crate::deployable::small::npc_vending_port::install_default_sell_orders(&mut m);
    } else {
        vend::install_default_sell_orders(&mut m);
    }
    let mut name_last_edited_by = 0;
    if let Some(r) = &record {
        load(&mut m, r, &def);
        name_last_edited_by = r.vending_machine.as_ref().map_or(0, |v| v.name_last_edited_by);
    }
    // DynamicPricingServerInit: `lastHourCheck = 0f` (a TimeSince: now)
    let last_hour_check = crate::determinism::start::time(world);
    // a prefab's template names another run's keeper
    let attached = record.as_deref().and_then(|r| r.npc_vending_machine.as_ref()).map(|n| n.attached_npc.0);
    let next_order_refresh = match &record {
        Some(r) => r.npc_vending_machine.as_ref().map_or(0.0, |n| crate::determinism::start::load_time(world) + n.next_refresh),
        None if m.invisible && def.block_refresh_on_load => super::vending_invisible::next_order_refresh(world),
        None => 0.0,
    };
    world.entity_mut(e).insert(Vending { m, name_last_edited_by, last_hour_check, next_order_refresh });
    super::vending_invisible::load(world, e, attached);
    let has_template_marker = crate::children::has_marker_template(world, e);
    let drone = super::vending_drone::drone_accessible(world, e);
    with_machine(world, e, |env, m| {
        m.set(crate::base::flags::RESERVED3, drone);
        m.set(RESERVED10, false);
        vend::refresh_sell_order_stock_level(env, m, None);
        if !has_template_marker {
            vend::update_map_marker(env, m, false);
        }
    });
    // a replayed window's save is a running server's snapshot: vanilla loaded long before the window
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    // SaveRestore.Load after Spawn: ItemContainer.Load's inserts dirty the inventory ServerInit made
    let loads_items = record.as_ref().and_then(|r| r.storage_box.as_deref()?.contents.as_deref()).is_some_and(|c| !c.contents.is_empty());
    if loads_items && !live {
        with_machine(world, e, |env, m| vend::on_inventory_dirty(env, m.id));
    }
    if npc {
        if record.is_none() || (!def.block_refresh_on_load && !live) {
            ctx::invoke(world, e, timer(Timer::InstallFromVendingOrders), 1.0);
        }
        let prefab = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.prefab_id);
        let refill = refill_time(world, prefab).unwrap_or(1.0);
        crate::entity::invoke_handler::invoke_randomized(world, e, REFILL, 1.0, refill, REFILL_RANDOM);
        // TODO(exact): a saved machine's `refillTimes` are not in its save, so off the handler it never restocks
        if record.is_none() && !invoke_lockstep::on_handler(world) {
            invoke::schedule_repeating(world, e, Invoke::MachineRefill, 1.0);
        }
        crate::entity::invoke_handler::invoke_randomized(world, e, "NPCVendingMachine.HourCheck", 1.0, 15.0, 0.1);
        if def.block_refresh_on_load {
            use super::vending_invisible::{CHECK_SELL_ORDER_REFRESH, REFRESH_CHECK};
            let delay = invoke_lockstep::saved_delay(world, e, CHECK_SELL_ORDER_REFRESH).unwrap_or(REFRESH_CHECK);
            ctx::invoke_repeating(world, e, timer(Timer::CheckSellOrderRefresh), delay, REFRESH_CHECK);
        }
    }
    if machine::is_shop_machine(world, e) {
        machine::server_init(world, e);
    }
}

/// port: VendingMachine.Load (fromDisk) —
/// orders, stats, sales data; an invisible machine's order list from its manifest's `vmoIndex`.
/// port: NPCVendingMachine.Load
/// port: InvisibleVendingMachine.Load
#[crate::probe::hit]
fn load(m: &mut Machine, r: &rsf_proto::generated::protobuf::Entity, def: &NpcDef) {
    if let Some(c) = r.vending_machine.as_ref().and_then(|v| v.sell_order_container.as_ref()) {
        m.orders = c.sell_orders.iter().map(order_of).collect();
    }
    if let (Some(v), Some(n)) = (r.vending_machine.as_ref(), m.npc.as_mut())
        && m.invisible
        && !def.manifest.is_empty()
    {
        n.orders = usize::try_from(v.vmo_index).ok().and_then(|i| def.manifest.get(i).cloned().flatten());
    }
    if let (Some(s), Some(h)) = (r.vending_machine_stats.as_ref(), m.history.as_mut()) {
        h.0 = s.purchase_history.iter().map(purchase_of).collect();
        h.1 = s.customers.iter().copied().zip(s.customers_visits.iter().copied()).collect();
    }
    if let (Some(p), Some(n)) = (r.vending_dynamic_pricing.as_ref(), m.npc.as_mut()) {
        n.sales = Some(p.all_sales_data.iter().map(sales_of).collect());
        n.time_to_next_sales_update = p.time_to_next_sales_update;
    }
}

/// port: VendingMachine.PostServerLoad (+ NPCVendingMachine's) for every loaded machine:
/// `Reserved10` off, the refresh, the map marker; NPC machines reinstall in 1 s — not in a
/// replayed window, whose save is a running server's snapshot.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let mut es: Vec<(u64, Entity)> = world.query::<(Entity, &Vending)>().iter(world).map(|(e, v)| (v.m.id, e)).collect();
    es.sort_unstable();
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    for (_, e) in es {
        let npc = with_machine(world, e, |env, m| {
            m.set(RESERVED10, false);
            vend::refresh_sell_order_stock_level(env, m, None);
            vend::update_map_marker(env, m, false);
            m.npc.is_some()
        });
        if npc == Some(true) && !live && !vending_defs::of(world, e).block_refresh_on_load {
            ctx::invoke(world, e, timer(Timer::InstallFromVendingOrders), 1.0);
        }
    }
}

/// Lockstep's `InstallFromVendingOrders` of a machine present at its start: skipped where
/// `post_server_load` skips (a replayed window, `BlockOrderRefreshOnLoad`).
pub fn lockstep_install(world: &mut World, e: Entity) {
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if !live && world.get::<Vending>(e).is_some_and(|v| v.m.npc.is_some()) && !vending_defs::of(world, e).block_refresh_on_load {
        run_npc(world, e, "InstallFromVendingOrders");
    }
}

/// The NPC machine invokes: `InstallFromVendingOrders` (one-shot), `Refill`, `HourCheck`.
pub fn run_npc(world: &mut World, e: Entity, method: &str) {
    match method {
        "InstallFromVendingOrders" => {
            let tag = Some(ctx::net_id(world, e));
            crate::rand::with_scope(world, tag, |w| with_machine(w, e, vend::install_from_vending_orders));
        }
        REFILL => {
            with_machine(world, e, vend::refill);
        }
        "NPCVendingMachine.HourCheck" => hour_check(world, e),
        _ => {}
    }
}

const REFILL: &str = "NPCVendingMachine.Refill";
const REFILL_RANDOM: f32 = 0.1;

/// `Refill` off lockstep's handler. TODO(exact): `HourCheck` runs on the handler only.
pub fn refill_invoke(world: &mut World, e: Entity) {
    // the start frame's list took it over
    if world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        return;
    }
    let repeat = ctx::prefab(world, e).and_then(|p| refill_time(world, p.id)).unwrap_or(1.0);
    invoke_lockstep::rearm_jittered(world, e, Invoke::MachineRefill, REFILL, (repeat, REFILL_RANDOM));
    run_npc(world, e, REFILL);
}

/// port: NPCVendingMachine.HourCheck — `Time.time - lastHourCheck` elapsed; the clock moves only
/// when dynamic pricing applies.
#[crate::probe::hit]
pub fn hour_check(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    let Some(last) = world.get::<Vending>(e).map(|v| v.last_hour_check) else { return };
    let applied = with_machine(world, e, |env, m| {
        vend::hour_check(env, m, now - last);
        m.npc.as_ref().is_some_and(|n| !n.bypass_dynamic_pricing && n.cfg.enabled)
    });
    if applied == Some(true)
        && let Some(mut v) = world.get_mut::<Vending>(e)
    {
        v.last_hour_check = now;
    }
}

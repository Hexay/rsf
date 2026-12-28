//! `Marketplace`: the charge that lets its terminals take orders, and its drones. `Flags.On` is `acceptingOrders`,
//! the `ChargeFraction` sync var the charge rounded to 0.01.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{DeliveryDrone, Entity as ProtoEntity, SubEntityList};
use rsf_unity::mathf;

use super::{Timer, terminal, timer};
use crate::base::flags::ON;
use crate::conn::convars;
use crate::deployable::ctx;
use crate::deployable::signs::access::OwnerId;
use crate::entity::bounds::{StoredRotation, world_frame};
use crate::entity::saved::Restored;
use crate::entity::spawn::{create_prefab_with, finish_entity};
use crate::entity::sync_vars;
use crate::math::Vec3;
use crate::math::unity::transform::{Local, transform_point};
use crate::truth::Prefabs;
use crate::vehicle::ballista::pose::entity_chain;

pub const CLASS: &str = "Marketplace";
pub const DRONE: &str = "DeliveryDrone";
const CHARGE_FRACTION: u8 = 0;
const TICK: f32 = 1.0;
const TICK_RANDOM: f32 = 0.1;

/// Vanilla's unsaved charge state of a [`CLASS`].
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct MarketCharge {
    pub(super) current: f32,
    pub(super) last_tick: f32,
    pub(super) accepting: bool,
    pub(super) applied: bool,
    pub(super) restored: bool,
}

fn grid_enabled(world: &World) -> bool {
    convars::flag(world, "powergrid.enabled", true)
}

fn capacity(world: &World) -> f32 {
    mathf::max(convars::float(world, "powergrid.marketplacechargecapacity", 100.0), 1.0)
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn charge_fraction(world: &World, e: Entity) -> f32 {
    sync_vars::bytes(world, e).and_then(|b| b.first_chunk()).map_or(0.0, |b| f32::from_le_bytes(*b))
}

/// port: Marketplace.set_ChargeFraction
#[crate::probe::hit]
fn set_charge_fraction(world: &mut World, e: Entity, v: f32) {
    if charge_fraction(world, e) == v {
        return;
    }
    let Some(mut rec) = world.get_mut::<Restored>(e) else { return };
    let Some(base) = rec.0.base_entity.as_deref_mut() else { return };
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    if b.len() < 4 {
        b.resize(4, 0);
    }
    b[0..4].copy_from_slice(&v.to_le_bytes());
    sync_vars::queue(world, e, CHARGE_FRACTION, layout);
}

/// port: Marketplace.ServerInit
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let now = ctx::now(world);
    world.entity_mut(e).insert(MarketCharge { last_tick: now, ..Default::default() });
    ctx::invoke_randomized(world, e, timer(Timer::ServerChargeTick), TICK, TICK, TICK_RANDOM);
}

/// The terminals are the template's children, so its record here is what is left of `terminalEntities`.
/// port: Marketplace.SpawnSubEntities
/// TODO(exact): a loaded marketplace makes no missing terminal again and kills none too many.
#[crate::probe::hit]
pub fn children_spawned(world: &mut World, e: Entity) {
    if !ctx::is(world, e, CLASS) {
        return;
    }
    let mut ids = Vec::new();
    for t in terminals(world, e) {
        terminal::setup(world, t, e);
        ids.push(NetworkableId(ctx::net_id(world, t)));
    }
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.sub_entity_list = Some(Box::new(SubEntityList { sub_entity_ids: ids }));
    }
    refresh_terminal_power_flags(world, e);
}

fn terminals(world: &mut World, e: Entity) -> Vec<Entity> {
    let mut all = crate::children::parented_children(world, e);
    all.retain(|&t| ctx::is(world, t, terminal::CLASS));
    all
}

/// port: Marketplace.Save — the list is there before its terminals are.
#[crate::probe::hit]
pub fn save(msg: &mut ProtoEntity) {
    msg.sub_entity_list.get_or_insert_with(Default::default);
}

/// port: Marketplace.Server_CanAcceptOrder
#[crate::probe::hit]
pub fn can_accept_order(world: &World, e: Entity) -> bool {
    !grid_enabled(world) || world.get::<MarketCharge>(e).is_some_and(|c| c.accepting)
}

/// port: Marketplace.ServerChargeTick — `InvokeRandomized(1, 1, 0.1)`.
#[crate::probe::hit]
pub fn server_charge_tick(world: &mut World, e: Entity) {
    ctx::rearm_randomized(world, e, timer(Timer::ServerChargeTick), TICK, ("Marketplace.ServerInit", TICK_RANDOM));
    let time = ctx::now(world);
    let Some(mut c) = world.get_mut::<MarketCharge>(e) else { return };
    let dt = time - c.last_tick;
    c.last_tick = time;
    restore_charge(world, e);
    if !grid_enabled(world) {
        return set_accepting_orders(world, e, true);
    }
    let (rate, cap) = (charge_rate(world), capacity(world));
    if let Some(mut c) = world.get_mut::<MarketCharge>(e) {
        c.current = mathf::clamp(c.current + rate * dt, 0.0, cap);
    }
    refresh_charge_state(world, e);
}

/// port: Marketplace.Server_RestoreCharge
#[crate::probe::hit]
fn restore_charge(world: &mut World, e: Entity) {
    let current = mathf::clamp01(charge_fraction(world, e)) * capacity(world);
    let Some(mut c) = world.get_mut::<MarketCharge>(e).filter(|c| !c.restored) else { return };
    (c.current, c.restored) = (current, true);
    refresh_charge_state(world, e);
}

/// port: Marketplace.Server_GetChargeRate
#[crate::probe::hit]
fn charge_rate(world: &World) -> f32 {
    let fuses = crate::io::grid::power_plant_fuses(world);
    let convar = |n: &str, d: f32| mathf::max(convars::float(world, n, d), 0.0);
    if fuses <= 0 {
        return 0.0 - convar("powergrid.marketplacedrainrate", 0.05);
    }
    if fuses < convars::int(world, "powergrid.marketplaceminimumfusestocharge", 4) {
        return 0.0;
    }
    fuses as f32 * convar("powergrid.marketplacechargeperfuse", 0.01)
}

/// port: Marketplace.Server_RefreshChargeState
#[crate::probe::hit]
fn refresh_charge_state(world: &mut World, e: Entity) {
    if !grid_enabled(world) {
        return set_accepting_orders(world, e, true);
    }
    let Some(&MarketCharge { current, .. }) = world.get(e) else { return };
    let cap = capacity(world);
    let needed = cap * mathf::clamp01(convars::float(world, "powergrid.marketplacerequiredchargefraction", 0.5));
    set_accepting_orders(world, e, current >= needed);
    let fraction = mathf::round_to_int(mathf::clamp01(current / cap) * 100.0) as f32 / 100.0;
    if !mathf::approximately(fraction, charge_fraction(world, e)) {
        set_charge_fraction(world, e, fraction);
    }
}

/// port: Marketplace.Server_SetAcceptingOrders
#[crate::probe::hit]
fn set_accepting_orders(world: &mut World, e: Entity, accepting: bool) {
    let Some(mut c) = world.get_mut::<MarketCharge>(e).filter(|c| !c.applied || c.accepting != accepting) else { return };
    (c.accepting, c.applied) = (accepting, true);
    ctx::set(world, e, ON, accepting);
    refresh_terminal_power_flags(world, e);
}

/// port: Marketplace.Server_RefreshTerminalPowerFlags
#[crate::probe::hit]
fn refresh_terminal_power_flags(world: &mut World, e: Entity) {
    let power = can_accept_order(world, e);
    for t in terminals(world, e) {
        terminal::set_marketplace_has_power(world, t, power);
    }
}

fn launch(world: &World, e: Entity) -> Option<(rsf_physics::Vec3, rsf_physics::Quat)> {
    let launch = world.resource::<Prefabs>().field_poses.get(ctx::prefab(world, e)?.id, "droneLaunchPoint")?;
    let mut chain = entity_chain(world, e);
    chain.push(Local { position: launch.position, rotation: launch.rotation, scale: launch.lossy_scale });
    Some((transform_point(&chain, rsf_physics::Vec3::ZERO), launch.rotation))
}

/// `droneLaunchPoint.position`
pub fn launch_point(world: &World, e: Entity) -> Option<rsf_physics::Vec3> {
    launch(world, e).map(|l| l.0)
}

/// port: Marketplace.ReturnDrone
#[crate::probe::hit]
pub fn return_drone(world: &mut World, _e: Entity, delivery_drone: Entity) {
    let job = super::drone_state::errand(world, delivery_drone);
    if let Some(t) = super::drone_state::referred(world, job.terminal_id.0, terminal::CLASS) {
        terminal::complete_order(world, t, job.vending_machine_id.0);
    }
    crate::entity::kill::kill(world, delivery_drone);
}

/// port: Marketplace.SendDrone
#[crate::probe::hit]
pub fn send_drone(world: &mut World, e: Entity, player: Entity, source_terminal: Entity, vending_machine: Entity) -> Option<Entity> {
    let path = ctx::prefab(world, e)?.io.as_ref()?.get("deliveryDronePrefab")?.as_str()?;
    let prefab = world.resource::<Prefabs>().id_of(path)?;
    let (at, turn) = launch(world, e)?;
    let at: Vec3 = at.into();
    let stored = StoredRotation::new(world_frame(world, e).1.mul_native(turn));
    let owner = OwnerId(ctx::userid(world, player));
    let drone = create_prefab_with(world, None, prefab, at, stored.euler, Vec3::new(1.0, 1.0, 1.0), (stored, owner))?;
    finish_entity(world, drone);
    let id = |w: &World, e| NetworkableId(ctx::net_id(w, e));
    let errand = DeliveryDrone { marketplace_id: id(world, e), terminal_id: id(world, source_terminal), vending_machine_id: id(world, vending_machine), state: 0 };
    super::drone_state::setup(world, drone, errand);
    Some(drone)
}

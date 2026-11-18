//! `ExcavatorSignalComputer`: charges to 600 (powered, or always for the deep sea islands'
//! `DeepSeaSignalComputer`), then `RequestSupplies` calls a cargo plane to a drop point ± 3 m.
//! Fields: truth deepsea.json `excavatorSignalComputers` (drop points in prefab space).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_plugins::Hook;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, IOEntity};

use super::Timer;
use crate::base::flags::{RESERVED7, RESERVED8, RESERVED9};
use crate::deployable::ctx;
use crate::determinism::start::time;
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::invoke_handler::{self, InvokeHandler};
use crate::entity::rpc_server::RpcError;
use crate::math::unity::transform::{local, transform_point};
use crate::plugins::event_hooks as hooks;

pub const CHARGE_THINK: &str = "ExcavatorSignalComputer.ChargeThink";
const REQUEST_SUPPLIES: u32 = 1_824_723_998;
/// `chargeNeededForSupplies` / `automaticChargeNeededForSupplies` (server vars, default).
const CHARGE_NEEDED: f32 = 600.0;
/// `Invoke(StopTransmitting, 5f)`.
const TRANSMIT_FOR: f32 = 5.0;

#[derive(Debug, Clone)]
pub struct SignalDef {
    drop_points: Vec<[f32; 3]>,
    max_supplies: i32,
    requires_power: bool,
    start_charge: (f32, f32),
    plane: String,
}

/// deepsea.json's `excavatorSignalComputers` by prefab id.
#[derive(Resource, Debug, Default)]
pub struct SignalDefs(HashMap<u32, SignalDef>);

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SignalComputer {
    pub charge: f32,
    last_charge_time: f32,
    supplies_called: i32,
}

fn def(v: &serde_json::Value) -> Option<SignalDef> {
    let f = |k: &str| v.get(k).and_then(serde_json::Value::as_f64).map(|x| x as f32);
    let p = |v: &serde_json::Value| Some(["x", "y", "z"].map(|k| v.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32));
    Some(SignalDef {
        drop_points: v.get("dropPoints")?.as_array()?.iter().filter_map(p).collect(),
        max_supplies: v.get("maxNumSuppliesCalled")?.as_i64()? as i32,
        requires_power: v.get("requiresPowerToCharge")?.as_bool()?,
        start_charge: (f("startChargeMin")?, f("startChargeMax")?),
        plane: v.get("supplyPlanePrefab")?.as_str()?.to_owned(),
    })
}

/// deepsea.json's `excavatorSignalComputers` as [`SignalDefs`].
pub fn load(world: &mut World, json: &serde_json::Value) {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let all = json.get("excavatorSignalComputers").and_then(|n| n.as_object()).into_iter().flatten();
    let defs = SignalDefs(all.filter_map(|(path, v)| Some((prefabs.id_of(path)?, def(v)?))).collect());
    world.insert_resource(defs);
}

fn def_of(world: &mut World, e: Entity) -> Option<SignalDef> {
    if !world.contains_resource::<SignalDefs>() {
        let path = world.resource::<crate::config::ServerConfig>().truth.join("deepsea.json");
        let json = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        load(world, &json);
    }
    let prefab = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    world.resource::<SignalDefs>().0.get(&prefab).cloned()
}

/// port: ExcavatorSignalComputer.GetChargeNeededForSupplies — both defaults are 600.
#[crate::probe::hit]
fn charge_needed() -> f32 {
    CHARGE_NEEDED
}

/// port: ExcavatorSignalComputer.HasSuppliesRemaining
#[crate::probe::hit]
fn has_supplies_remaining(d: &SignalDef, s: &SignalComputer) -> bool {
    d.max_supplies == -1 || s.supplies_called < d.max_supplies
}

/// port: ExcavatorSignalComputer.IsPowered
#[crate::probe::hit]
fn is_powered(world: &World, e: Entity) -> bool {
    ctx::has(world, e, RESERVED8)
}

/// port: ExcavatorSignalComputer.OnEntityMessage — the diesel engine's on/off is its power.
#[crate::probe::hit]
pub fn on_engine_message(world: &mut World, e: Entity, on: bool) {
    if world.get::<SignalComputer>(e).is_some() {
        ctx::set(world, e, RESERVED8, on);
    }
}

/// port: ExcavatorSignalComputer.ServerInit (+ Load of a restored record's charge and count)
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "ExcavatorSignalComputer") {
        return;
    }
    let Some(d) = def_of(world, e) else {
        tracing::warn!("ExcavatorSignalComputer {}: no deepsea.json excavatorSignalComputers entry", ctx::net_id(world, e));
        return;
    };
    let io = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.io_entity.as_deref().cloned());
    let mut s = SignalComputer { last_charge_time: time(world), ..Default::default() };
    if let Some(io) = io {
        (s.charge, s.supplies_called) = (io.generic_float1, io.generic_int1);
    }
    world.entity_mut(e).insert(s);
    if world.contains_resource::<InvokeHandler>() {
        invoke_handler::invoke_randomized(world, e, CHARGE_THINK, 0.0, 1.0, 0.0);
    } else {
        schedule(world, e, Invoke::Event(Timer::ChargeThink), 0.0);
    }
    if !d.requires_power {
        ctx::set(world, e, RESERVED8, true);
        let (min, max) = d.start_charge;
        let charge = crate::rand::range(world, "ExcavatorSignalComputer.ServerInit", min, max) * charge_needed();
        world.entity_mut(e).insert(SignalComputer { charge, ..s });
    }
}

/// port: ExcavatorSignalComputer.PostServerLoad (every restored one)
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let es: Vec<Entity> = world.query_filtered::<Entity, With<SignalComputer>>().iter(world).collect();
    for e in es {
        let Some(d) = def_of(world, e) else { continue };
        let changed = ctx::set_local(world, e, RESERVED8, !d.requires_power) | ctx::set_local(world, e, RESERVED7, false);
        if changed {
            ctx::update(world, e);
        }
    }
}

/// Ours' timer outside lockstep: the next run first, then the think.
pub fn charge_think_timer(world: &mut World, e: Entity) {
    schedule(world, e, Invoke::Event(Timer::ChargeThink), 1.0);
    charge_think(world, e);
}

/// port: ExcavatorSignalComputer.ChargeThink
#[crate::probe::hit]
pub fn charge_think(world: &mut World, e: Entity) {
    let (Some(mut s), Some(d)) = (world.get::<SignalComputer>(e).copied(), def_of(world, e)) else { return };
    let before = s.charge;
    let now = time(world);
    let dt = now - s.last_charge_time;
    s.last_charge_time = now;
    if is_powered(world, e) && has_supplies_remaining(&d, &s) {
        s.charge += dt;
    }
    s.charge = s.charge.clamp(0.0, charge_needed());
    world.entity_mut(e).insert(s);
    let flagged = ctx::set_local(world, e, RESERVED7, s.charge >= charge_needed());
    if flagged || before != s.charge {
        ctx::update(world, e);
    }
}

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if msg.name_id != REQUEST_SUPPLIES || world.get::<SignalComputer>(target).is_none() {
        return Ok(false);
    }
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id) else { return Ok(false) };
    if crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        request_supplies(world, target, Some(player));
    }
    Ok(true)
}

/// port: ExcavatorSignalComputer.RequestSupplies — `player` = `rpc.player` (None: a scenario call).
#[crate::probe::hit]
pub fn request_supplies(world: &mut World, e: Entity, player: Option<Entity>) {
    let (Some(s), Some(d)) = (world.get::<SignalComputer>(e).copied(), def_of(world, e)) else { return };
    let ready = ctx::has(world, e, RESERVED7) && is_powered(world, e) && s.charge >= charge_needed() && has_supplies_remaining(&d, &s);
    if !ready || player.is_some_and(|p| hooks::supplies(world, Hook::OnExcavatorSuppliesRequest, e, p, None)) {
        return;
    }
    let mut plane = None;
    let site = "ExcavatorSignalComputer.RequestSupplies";
    if !d.drop_points.is_empty() {
        let i = crate::rand::range_int(world, site, 0, d.drop_points.len() as i32) as usize;
        let [x, y, z] = d.drop_points[i];
        let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
        let root = local(pos, crate::entity::bounds::rotation_of(world, e));
        let p = transform_point(&[root], rsf_physics::v3(x, y, z));
        let ox = crate::rand::range(world, site, -3.0, 3.0);
        let oz = crate::rand::range(world, site, -3.0, 3.0);
        let drop = rsf_physics::v3(p.x + ox, p.y, p.z + oz);
        let origin = crate::math::Vec3::new(0.0, 0.0, 0.0);
        plane = super::spawn_with(world, &d.plane, origin, |world, plane| super::cargo_plane::init_drop_position(world, plane, drop));
    }
    if let Some(p) = player {
        hooks::supplies(world, Hook::OnExcavatorSuppliesRequested, e, p, plane);
    }
    let charge = s.charge - charge_needed();
    world.entity_mut(e).insert(SignalComputer { charge, supplies_called: s.supplies_called + 1, ..s });
    ctx::set_local(world, e, RESERVED7, false);
    ctx::set_local(world, e, RESERVED9, true);
    schedule(world, e, Invoke::Event(Timer::StopTransmitting), TRANSMIT_FOR);
    ctx::update(world, e);
}

/// `rsf.set <tag> chargePower <v>` (tools/tap Scenario.cs, a field write; ChargeThink clamps it).
pub fn scenario_set(world: &mut World, e: Entity, field: &str, value: &str) -> Option<bool> {
    let mut s = world.get_mut::<SignalComputer>(e).filter(|_| field == "chargePower")?;
    let Ok(v) = value.parse::<f32>() else { return Some(false) };
    s.charge = v;
    Some(true)
}

/// `rsf.call <tag> RequestSupplies <player>`: the RPC body, past its guards.
pub fn scenario_call(world: &mut World, e: Entity, method: &str) -> Option<String> {
    (method == "RequestSupplies" && world.get::<SignalComputer>(e).is_some()).then(|| request_supplies(world, e, None)).map(|()| String::new())
}

/// port: ExcavatorSignalComputer.StopTransmitting
#[crate::probe::hit]
pub fn stop_transmitting(world: &mut World, e: Entity) {
    ctx::set(world, e, RESERVED9, false);
}

/// port: ExcavatorSignalComputer.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<SignalComputer>(e) else { return };
    let io = IOEntity { generic_float1: s.charge, generic_float2: charge_needed(), generic_int1: s.supplies_called, ..Default::default() };
    msg.io_entity = Some(Box::new(io));
}

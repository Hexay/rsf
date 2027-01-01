//! A horse that tows a siege weapon: the prefab's `Server/TowingTrigger`, the attach and detach RPCs and
//! `TowingAttachment`. Only a horse the PhysX scene holds tows (`tow_joints`): another finds nothing in reach.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_physics::{Geom, Obb, Vec3, v3};

use super::Vehicle;
use super::conditionals::body_data::BodyShape;
use super::conditionals::data::ModuleData;
use super::engine::Engine;
use crate::base::flags::{self, RESERVED12, RESERVED14};
use crate::deployable::ctx::{self, Args};
use crate::entity::invoke::{self, Invoke};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, Networkable, trigger_frame};
use crate::item_physics::physx::tow_joints;
use crate::math::unity::transform::{Local, world_position, world_rotation};

pub const SERVER_REQUEST_TOW: u32 = 3_979_037_781;
pub const SERVER_REQUEST_DETACH: u32 = 3_395_302_925;
const ANGLE_ERROR: (&str, &str) = ("horse_tow_error", "Straighten up to tow");
const ATTACH_EFFECT: &str = "assets/content/vehicles/horse/effects/horse-attach.prefab";
const DETACH_EFFECT: &str = "assets/content/vehicles/horse/effects/horse-detach.prefab";
/// The trigger's interest layer.
const ANCHOR_LAYER: u8 = 19;
const KINEMATIC_MASS: f32 = 10_000.0;

/// `towingTrigger`'s contents and state, `towableEntity`, `towingEntityId` and `TowingAttachment`'s fields, by net id.
#[derive(Debug, Clone, Default)]
pub struct HorseTow {
    pub inside: Vec<u64>,
    pub trigger_off: bool,
    pub towable: u64,
    pub id: u64,
    other: u64,
    ideal_force: f32,
    /// The record's tow is still to be taken up ([`load`]).
    loading: bool,
}

impl HorseTow {
    pub fn saved(world: &World, e: Entity) -> HorseTow {
        let id = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.horse.as_deref()).map_or(0, |h| h.tow_entity_id.0);
        HorseTow { id, loading: id != 0, ..HorseTow::default() }
    }
}

fn by_id(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|_| id != 0)
}

fn state(world: &World, horse: Entity) -> HorseTow {
    world.get::<Vehicle>(horse).map(|v| v.tow.clone()).unwrap_or_default()
}

fn edit(world: &mut World, horse: Entity, f: impl FnOnce(&mut HorseTow)) {
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        f(&mut v.bypass_change_detection().tow);
    }
}

fn is_towing(world: &World, e: Entity) -> bool {
    flags::has(world, e, RESERVED14)
}

/// `towingTrigger`'s contents after the frame. TODO(exact): vanilla's enter and leave run inside the fixed step.
pub fn update_triggers(world: &mut World) {
    let all: Vec<(u64, Entity, bool, bool)> = crate::entity::net_cached::with_query::<(&Networkable, Entity, &Engine), (), _>(world, |q, w| {
        q.iter(w).map(|(n, e, en)| (n.id.0, e, en.0.kind == rsf_vehicle::Kind::Horse, en.0.kind.is_siege())).collect()
    });
    let mut horses: Vec<_> = all.iter().filter(|v| v.2 && tow_joints::holds(world, v.1)).collect();
    horses.sort_unstable();
    let mut siege: Vec<_> = all.iter().filter(|v| v.3).collect();
    siege.sort_unstable();
    for &&(_, horse, ..) in &horses {
        let tow = state(world, horse);
        if tow.trigger_off || (siege.is_empty() && tow.inside.is_empty()) {
            continue;
        }
        let Some((volume, _)) = trigger_frame::prefab_trigger(world, horse, "TriggerTowing") else { continue };
        let now: Vec<u64> = siege.iter().filter(|s| anchors(world, s.1).iter().any(|a| Geom::Box(*a).overlaps(&volume))).map(|s| s.0).collect();
        if now == tow.inside {
            continue;
        }
        edit(world, horse, |t| t.inside.clone_from(&now));
        for _ in tow.inside.iter().filter(|s| !now.contains(s)) {
            handle_tow_trigger_leave(world, horse);
        }
        for &s in now.iter().filter(|s| !tow.inside.contains(s)) {
            handle_tow_trigger(world, horse, s);
        }
    }
}

/// A siege weapon's boxes on the trigger's interest layer.
fn anchors(world: &World, e: Entity) -> Vec<Obb> {
    let body = world.get::<Networkable>(e).and_then(|n| world.get_resource::<ModuleData>()?.rides.get(&n.prefab_id));
    let root = crate::vehicle::ballista::pose::entity_chain(world, e);
    let solid = body.into_iter().flat_map(|b| &b.prefab.colliders).filter(|c| c.layer == ANCHOR_LAYER && c.active && c.enabled && !c.trigger);
    solid
        .filter_map(|c| {
            let BodyShape::Box { center, size } = &c.shape else { return None };
            let levels = c.levels.iter().map(|l| Local { position: l.position, rotation: l.rotation, scale: l.scale });
            let chain: Vec<Local> = root.iter().copied().chain(levels).collect();
            let (at, rotation) = (world_position(&chain), world_rotation(&chain));
            Some(Obb { center: at + rotation.rotate(*center), rotation, half: *size * 0.5 })
        })
        .collect()
}

fn can_tow(world: &mut World, horse: Entity, on: bool) {
    ctx::rpc_group(world, horse, "CLIENT_CanTow", Args::default().bool(on));
}

/// port: RidableHorse.HandleTowTrigger
#[crate::probe::hit]
fn handle_tow_trigger(world: &mut World, horse: Entity, other: u64) {
    let free = by_id(world, other).is_some_and(|o| !is_towing(world, o));
    edit(world, horse, |t| t.towable = if free { other } else { 0 });
    can_tow(world, horse, free);
}

/// port: RidableHorse.HandleTowTriggerLeave
#[crate::probe::hit]
fn handle_tow_trigger_leave(world: &mut World, horse: Entity) {
    can_tow(world, horse, false);
    edit(world, horse, |t| t.towable = 0);
}

/// `towingTrigger.SetActive`: switched off, everything in it leaves.
pub fn set_trigger(world: &mut World, horse: Entity, active: bool) {
    let inside = state(world, horse).inside;
    edit(world, horse, |t| {
        t.trigger_off = !active;
        t.inside.clear();
    });
    for _ in inside.iter().filter(|_| !active) {
        handle_tow_trigger_leave(world, horse);
    }
}

/// The two RPCs (guards IsVisible(3), MaxDistance(3), CallsPerSecond(1)); `false`: no horse.
pub fn on_rpc(world: &mut World, player: Entity, horse: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if !ctx::is(world, horse, "RidableHorse") {
        return Ok(false);
    }
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, horse, msg.name_id) else { return Ok(false) };
    if crate::rpc_surface::dispatch::conditions(world, player, horse, decl, msg)? {
        if msg.name_id == SERVER_REQUEST_TOW {
            server_request_tow(world, player, horse);
        } else {
            server_request_detach(world, player, horse)?;
        }
    }
    Ok(true)
}

fn effect(world: &mut World, horse: Entity, path: &str) {
    crate::combat::effects::run_on(world, path, horse, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
}

/// port: RidableHorse.SERVER_RequestTow — the effect runs for a refused angle too.
#[crate::probe::hit]
fn server_request_tow(world: &mut World, player: Entity, horse: Entity) {
    if by_id(world, state(world, horse).towable).is_some() && !is_towing(world, horse) && !flags::has(world, horse, RESERVED12) {
        tow_attach(world, horse, Some(player));
        effect(world, horse, ATTACH_EFFECT);
    }
}

/// port: RidableHorse.SERVER_RequestDetach — on a ridden horse a player without a mount throws.
#[crate::probe::hit]
fn server_request_detach(world: &mut World, player: Entity, horse: Entity) -> Result<(), RpcError> {
    if !is_towing(world, horse) {
        return Ok(());
    }
    if super::mountable_port::is_mounted(world, horse) || super::base_vehicle::any_mounted(world, horse) {
        let Some(seat) = world.get::<super::Mounted>(player).map(|m| m.seat) else { return Err(RpcError::InHandler("SERVER_RequestDetach")) };
        if super::base_vehicle::vehicle_parent(world, seat) != Some(horse) {
            return Ok(());
        }
    }
    tow_detach(world, horse);
    effect(world, horse, DETACH_EFFECT);
    Ok(())
}

/// port: RidableHorse.Load (fromDisk, the tow), taken up in the first fixed step: both bodies stand then. Gotcha:
/// vanilla's siege weapon refuses if its own record, with the towed flag, was loaded before the horse's.
#[crate::probe::hit]
fn load(world: &mut World, horse: Entity) {
    let tow = state(world, horse);
    edit(world, horse, |t| t.loading = false);
    let Some(other) = by_id(world, tow.id) else { return };
    let order = super::attached_modules::load_order(world);
    let first = order.into_iter().find(|&e| e == horse || e == other);
    if super::attached_modules::live_save(world) || first == Some(horse) {
        edit(world, horse, |t| t.towable = tow.id);
        attach_if_straight(world, horse, other, None);
    }
}

/// port: RidableHorse.TowAttach
#[crate::probe::hit]
fn tow_attach(world: &mut World, horse: Entity, requester: Option<Entity>) {
    if let Some(other) = by_id(world, state(world, horse).towable).filter(|&o| !is_towing(world, o)) {
        attach_if_straight(world, horse, other, requester);
    }
}

fn attach_if_straight(world: &mut World, horse: Entity, other: Entity, requester: Option<Entity>) {
    let forward = |w: &World, e: Entity, field: &str| ctx::field_world_pose(w, e, field).map(|(_, q)| q.rotate(v3(0.0, 0.0, 1.0)));
    let (Some(a), Some(b)) = (forward(world, horse, "towingPoint"), forward(world, other, "towAnchor")) else { return };
    if a.dot(b) <= 0.5 {
        if let Some(player) = requester {
            crate::building::errors::show_toast(world, player, ANGLE_ERROR, &[]);
        }
        return;
    }
    let id = ctx::net_id(world, other);
    edit(world, horse, |t| t.id = id);
    ctx::rpc_group(world, horse, "CLIENT_SetTowId", Args::default().u64(id));
    attach_to(world, horse, other);
    invoke::schedule(world, horse, Invoke::TowTrigger(false), 0.0);
}

fn mass(world: &mut World, e: Entity) -> f32 {
    let kinematic = crate::item_physics::physx::cars::with_car(world, e, |_, c| c.kinematic).unwrap_or(false);
    if kinematic { KINEMATIC_MASS } else { super::horse_px::mass(world, e).unwrap_or(KINEMATIC_MASS) }
}

/// port: TowingAttachment.AttachTo
#[crate::probe::hit]
fn attach_to(world: &mut World, horse: Entity, other: Entity) {
    let (Some(a), Some(b)) = (ctx::field_point(world, horse, "towingPoint"), ctx::field_point(world, other, "towAnchor")) else { return };
    if !tow_joints::attach(world, horse, other, a, b) {
        tracing::warn!("TowingAttachment.AttachTo: no joint for {:?}", world.get::<Networkable>(horse).map(|n| n.id));
    }
    let accel = crate::conn::convars::get_or_set(world, "physics.towingmaxlinearaccelfromjoint", None).and_then(|v| v.parse().ok()).unwrap_or(40.0f32);
    let (ideal, id) = (mass(world, horse).min(mass(world, other)) * accel, ctx::net_id(world, other));
    edit(world, horse, |t| (t.other, t.ideal_force) = (id, ideal));
    flags::set(world, horse, RESERVED14, true);
    flags::set(world, other, RESERVED14, true);
    invoke::schedule(world, horse, Invoke::TowTrigger(false), 0.0);
    // BaseSiegeWeapon.OnTowAttach: its handbrake and sleep follow the flag (`engine::siege`)
    super::modular_car::lift_hold::enable_physics(world, other);
    crate::item_physics::physx::cars::with_car(world, other, |px, c| px.wake(c.id));
    if ctx::is(world, other, "Ballista") {
        super::boat_load::dismount_all_players(world, other);
    }
}

/// port: RidableHorse.TowDetach
#[crate::probe::hit]
pub fn tow_detach(world: &mut World, horse: Entity) {
    // Reserved14 means something else on other types (a lying sheep's RESTING)
    if !is_towing(world, horse) || !ctx::is(world, horse, "RidableHorse") {
        return;
    }
    edit(world, horse, |t| {
        if std::mem::take(&mut t.loading) {
            t.other = t.id;
        }
        t.id = 0;
    });
    ctx::rpc_group(world, horse, "CLIENT_SetTowId", Args::default().u64(0));
    can_tow(world, horse, false);
    edit(world, horse, |t| t.towable = 0);
    detach(world, horse);
}

/// port: TowingAttachment.Detach
#[crate::probe::hit]
fn detach(world: &mut World, horse: Entity) {
    tow_joints::detach(world, horse);
    flags::set(world, horse, RESERVED14, false);
    if let Some(other) = by_id(world, state(world, horse).other) {
        flags::set(world, other, RESERVED14, false);
    }
    edit(world, horse, |t| t.other = 0);
    invoke::schedule(world, horse, Invoke::TowTrigger(true), 1.0);
}

/// port: TowingAttachment.FixedUpdate — whether the horse still tows. Gotcha: a horse outside the scene (a replay's)
/// keeps its record's flag.
#[crate::probe::hit]
pub fn fixed_update(world: &mut World, horse: Entity, dt: f32) -> bool {
    if !tow_joints::holds(world, horse) {
        return true;
    }
    if state(world, horse).loading {
        load(world, horse);
    }
    let tow = state(world, horse);
    if by_id(world, tow.other).is_some() && tow_joints::move_to_normal_break_force(world, horse, tow.ideal_force, dt) {
        return true;
    }
    detach(world, horse);
    false
}

//! Ziplines: `ZiplineLaunchPoint` (power lines and floating city 4), its far-end `ZiplineArrivalPoint`, and the
//! `ZiplineMountable` a rider hangs from. [`targets`] finds where a line leads, [`ride`] moves the rider.
//! A launch point's targets and an arrival point's line live in their `Restored` record, which `Save` writes.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::VectorData;

use crate::base::flags::{self, BUSY};
use crate::deployable::ctx;
use crate::deployable::small::saves_port::{zipline_arrival_save, zipline_launch_load, zipline_launch_save};
use crate::entity::bounds::{self, StoredRotation};
use crate::entity::invoke::Invoke;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, invoke_lockstep, spawn};
use crate::math::unity::{add_v, distance_v, dot_v, normalized_v, rotate, scale_v, sub_v};
use crate::rpc_surface::{Guard, guards};
use crate::truth::Prefabs;

pub mod ride;
pub mod targets;

pub const MOUNT_PLAYER: u32 = 2_256_922_575;
/// entities.json classes whose raw prefab fields this module reads.
pub const RAW_FIELD_TYPES: [&str; 2] = ["ZiplineLaunchPoint", "ZiplineMountable"];
const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);

/// The module's invokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZiplineTimer {
    /// `ZiplineLaunchPoint.ClearBusy`
    ClearBusy,
    /// `ZiplineMountable.MovePlayerToPosition`, every frame
    MovePlayerToPosition,
}

impl ZiplineTimer {
    pub fn method(self) -> &'static str {
        match self {
            Self::ClearBusy => "ZiplineLaunchPoint.ClearBusy",
            Self::MovePlayerToPosition => "ZiplineMountable.MovePlayerToPosition",
        }
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: ZiplineTimer) {
    match t {
        ZiplineTimer::ClearBusy => clear_busy(world, e),
        ZiplineTimer::MovePlayerToPosition => {
            // first: arriving cancels it
            invoke_lockstep::rearm(world, e, Invoke::Zipline(t), 0.0);
            ride::move_player_to_position(world, e);
        }
    }
}

pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    let t = [ZiplineTimer::ClearBusy, ZiplineTimer::MovePlayerToPosition].into_iter().find(|t| t.method() == method);
    t.map(|t| run_timer(world, e, t)).is_some()
}

fn with_y(v: Vec3, y: f32) -> Vec3 {
    v3(v.x, y, v.z)
}

fn at(world: &World, e: Entity) -> Vec3 {
    bounds::position(world, e).unwrap_or(Vec3::ZERO)
}

fn field(world: &World, e: Entity, name: &str) -> Option<serde_json::Value> {
    crate::events::raw_field(world, e, name)
}

fn float(world: &World, e: Entity, name: &str) -> f32 {
    field(world, e, name).and_then(|v| v.as_f64()).unwrap_or_default() as f32
}

fn prefab_at(world: &World, e: Entity, name: &str) -> Option<u32> {
    world.resource::<Prefabs>().id_of(field(world, e, name)?.as_str()?)
}

/// `ziplineTargets`
pub fn targets_of(world: &World, launch: Entity) -> Vec<Vec3> {
    let mut out = Vec::new();
    zipline_launch_load(&mut out, world.get::<Restored>(launch).and_then(|r| r.0.zipline.as_deref()));
    out
}

fn wire(v: &Vec3) -> VectorData {
    VectorData { x: v.x, y: v.y, z: v.z }
}

/// port: ZiplineLaunchPoint.PostMapEntitySpawn — `LineDeparturePoint` is the launch point's own transform.
/// TODO(exact): UpdateBuildingBlocks: no building under the line, and the trees in it felled.
#[crate::probe::hit]
pub fn post_map_entity_spawn(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "ZiplineLaunchPoint") {
        return;
    }
    let (from, slack) = (at(world, e), float(world, e, "LineSlackAmount"));
    let forward = rotate(bounds::rotation_of(world, e), FORWARD);
    let found = targets::find_zipline_target(world, from, forward, slack);
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        zipline_launch_save(&mut r.0.zipline, &found);
    }
    if found.is_empty() {
        crate::entity::kill::kill(world, e);
        return;
    }
    let line = targets::calculate_zipline_points(from, &found, slack);
    let (Some(&first), Some(&last)) = (line.first(), line.last()) else { return };
    if distance_v(first, last) > 100.0
        && let Some(prefab) = prefab_at(world, e, "ArrivalPointRef")
    {
        let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
        let zero = crate::math::Vec3::ZERO;
        if let Some(a) = spawn::create_prefab(world, prefab, last.into(), zero, one) {
            if let Some(mut r) = world.get_mut::<Restored>(a) {
                zipline_arrival_save(&mut r.0.zipline_arrival, Some(&line));
            }
            spawn::finish_entity(world, a);
        }
    }
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: ZiplineLaunchPoint.OnRpcMessage
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, launch: Entity, msg: &RpcMessage) -> bool {
    if msg.name_id != MOUNT_PLAYER || !ctx::is(world, launch, "ZiplineLaunchPoint") {
        return false;
    }
    for g in [Guard::CallsPerSecond(2), Guard::IsVisible(3.0)] {
        if !guards::test(world, player, launch, msg.name_id, g) {
            tracing::debug!(target: "rsf_server::validate", "ZiplineLaunchPoint.MountPlayer: {g:?}");
            return true;
        }
    }
    mount_player(world, player, launch);
    true
}

/// port: ZiplineLaunchPoint.MountPlayer
#[crate::probe::hit]
fn mount_player(world: &mut World, player: Entity, launch: Entity) {
    let (from, found) = (at(world, launch), targets_of(world, launch));
    let refused = if flags::has(world, launch, BUSY) {
        Some("Busy")
    } else if !crate::loot::pickup::can_interact(world, player) {
        Some("CanInteract")
    } else if bounds::distance(world, player, from) > 3.0 {
        Some("too far")
    } else if !is_player_facing_valid_direction(world, launch, player) {
        Some("IsPlayerFacingValidDirection")
    } else if found.is_empty() {
        Some("no target")
    } else {
        None
    };
    if let Some(why) = refused {
        tracing::debug!(target: "rsf_server::validate", "ZiplineLaunchPoint.MountPlayer: {why}");
        return;
    }
    let look = |v: Vec3| crate::math::unity::look_rotation(normalized_v(v), Vec3::UP);
    let feet = at(world, player);
    let line_start = look(sub_v(with_y(found[0], from.y), from));
    let stored = StoredRotation::new(look(sub_v(from, with_y(feet, from.y))));
    let hang = add_v(feet, scale_v(Vec3::UP, 2.1));
    let line = targets::calculate_zipline_points(from, &found, float(world, launch, "LineSlackAmount"));
    let Some(prefab) = prefab_at(world, launch, "MountableRef") else { return };
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(seat) = spawn::create_prefab_with(world, None, prefab, hang.into(), stored.euler, one, stored) else { return };
    ride::set_destination(world, seat, line, from, line_start);
    spawn::finish_entity(world, seat);
    super::vine::mount_unchecked(world, player, seat);
    if world.get::<super::Mounted>(player).is_none_or(|m| m.seat != seat) {
        crate::entity::kill::kill(world, seat);
    }
    flags::set(world, launch, BUSY, true);
    invoke_lockstep::invoke(world, launch, Invoke::Zipline(ZiplineTimer::ClearBusy), 2.0);
}

/// port: ZiplineLaunchPoint.ClearBusy
#[crate::probe::hit]
fn clear_busy(world: &mut World, launch: Entity) {
    flags::set(world, launch, BUSY, false);
}

/// port: ZiplineLaunchPoint.IsPlayerFacingValidDirection
#[crate::probe::hit]
fn is_player_facing_valid_direction(world: &World, launch: Entity, player: Entity) -> bool {
    let head = crate::entity::player_eyes::head_forward(world, player);
    dot_v(head,rotate(bounds::rotation_of(world, launch), FORWARD)) > 0.2
}

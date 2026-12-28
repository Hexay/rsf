//! A player boat's `Sail`: raising and lowering it, its wind check and its two colliders (Sail.cs).
//! TODO(exact): RotateSail (its `DeployVolume.Check` with the sail's own layer masked out) and
//! IBoatBuildingPiece.OnAddedToBoat's instant raise (no boat is finished here).

use bevy_ecs::prelude::*;
use rsf_physics::library::{Part, PartShape};
use rsf_physics::{Quat, Vec3, v3};

use super::Handler;
use super::ctx::{self, Rpc};
use super::small::sail_stash_port as port;
use crate::base::flags::{BUSY, RESERVED3, RESERVED12, RESERVED13, RESERVED14};
use crate::entity::flags_port::{FlagsUpdateMode, is_broken, is_busy, start_set_flags};
use crate::entity::invoke_handler::{self, InvokeHandler};
use crate::entity::rpc_server::RpcError;
use crate::events::cargo::sub_entities_port::get_parent_player_boat;
use crate::privilege::player_boat::is_player_authed_on_child_entity;

pub const CLASS: &str = "Sail";
const LOWERED: i32 = RESERVED3;
const LOWERING: i32 = RESERVED12;
const RAISING: i32 = RESERVED13;
const WIND_BLOCKED: i32 = RESERVED14;
const CACHE_IS_WIND_BLOCKED: &str = "Sail.CacheIsWindBlocked";
/// `WindBlockedCheckPoints` under the sail (local position, rotation), from bones.json.
const CHECK_POINTS: [(Vec3, Quat); 2] = [(v3(0.0, 4.67, 0.0), HALF_TURN), (v3(0.0, 3.39, 0.0), HALF_TURN)];
const HALF_TURN: Quat = Quat { x: -0.0, y: 1.0, z: -0.0, w: 0.0 };
const WIND_MASK: i32 = 136_323_328;
/// Box sizes of `SailCollisionLowered` and `SailCollisionRaised`, from bones.json.
const LOWERED_COLLIDER: Vec3 = v3(3.0, 3.0, 0.21);
const RAISED_COLLIDER: Vec3 = v3(3.0, 1.0, 0.21);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    FullyRaised,
    FullyLowered,
    CacheIsWindBlocked,
}

impl Timer {
    pub const ALL: [Self; 3] = [Self::FullyRaised, Self::FullyLowered, Self::CacheIsWindBlocked];

    pub fn method(self) -> &'static str {
        match self {
            Self::FullyRaised => "Sail.OnFullyRaised",
            Self::FullyLowered => "Sail.OnFullyLowered",
            Self::CacheIsWindBlocked => CACHE_IS_WIND_BLOCKED,
        }
    }
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Sail(t)
}

pub fn handler(key: &str) -> Option<Handler> {
    match key {
        "Sail.RaiseSail" => Some(raise_sail),
        "Sail.LowerSail" => Some(lower_sail),
        _ => None,
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::FullyRaised => on_fully_raised(world, e),
        Timer::FullyLowered => on_fully_lowered(world, e),
        Timer::CacheIsWindBlocked => {
            let (_, repeat, random) = port::sail_init_shared();
            if !world.contains_resource::<InvokeHandler>() {
                let jitter = crate::rand::range(world, CACHE_IS_WIND_BLOCKED, -random, random);
                ctx::invoke(world, e, timer(t), repeat + jitter);
            }
            cache_is_wind_blocked(world, e);
        }
    }
}

/// InitShared's invoke (a new sail has none of ResetFlags' flags).
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, CLASS) {
        return;
    }
    let (initial, repeat, random) = port::sail_init_shared();
    if world.contains_resource::<InvokeHandler>() {
        invoke_handler::cancel_invoke(world, e, CACHE_IS_WIND_BLOCKED);
        invoke_handler::invoke_randomized(world, e, CACHE_IS_WIND_BLOCKED, initial, repeat, random);
    } else {
        ctx::invoke(world, e, timer(Timer::CacheIsWindBlocked), initial);
    }
}

/// port: Sail.Load — from the disk raised at once (`Raise(null, instant: true)`).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity) {
    if ctx::is(world, e, CLASS) {
        on_fully_raised(world, e);
    }
}

/// port: Sail.RaiseSail (guards IsVisible(3), CallsPerSecond(5)).
#[crate::probe::hit]
fn raise_sail(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    raise(world, rpc.target, rpc.player);
    Ok(())
}

/// port: Sail.LowerSail (guards IsVisible(3), CallsPerSecond(5)).
#[crate::probe::hit]
fn lower_sail(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    lower(world, rpc.target, rpc.player);
    Ok(())
}

/// port: Sail.CanBeRaised
#[crate::probe::hit]
fn can_be_raised(world: &mut World, e: Entity, player: Entity) -> bool {
    can_move(world, e, player) && ctx::has(world, e, LOWERED)
}

/// port: Sail.CanBeLowered
#[crate::probe::hit]
fn can_be_lowered(world: &mut World, e: Entity, player: Entity) -> bool {
    can_move(world, e, player) && !ctx::has(world, e, LOWERED)
}

fn can_move(world: &mut World, e: Entity, player: Entity) -> bool {
    is_player_authed_on_child_entity(world, e, player, true) &&is_child_of_interactable_player_boat(world, e) && !is_busy(world, e)
}

/// port: PlayerBoat.IsChildOfInteractablePlayerBoat
#[crate::probe::hit]
pub fn is_child_of_interactable_player_boat(world: &World, e: Entity) -> bool {
    get_parent_player_boat(world, Some(e), false).is_some_and(|boat| !is_broken(world, boat))
}

/// port: Sail.Raise(BasePlayer, bool) — a player's (not `instant`), with WaitForRaise.
#[crate::probe::hit]
fn raise(world: &mut World, e: Entity, player: Entity) {
    if can_be_raised(world, e, player) {
        set_flags(world, e, &[(BUSY, true), (RAISING, true)]);
        wait(world, e, Timer::FullyRaised, "RaiseDuration");
    }
}

/// port: Sail.Lower(BasePlayer) — with WaitForLower.
#[crate::probe::hit]
fn lower(world: &mut World, e: Entity, player: Entity) {
    if can_be_lowered(world, e, player) {
        set_flags(world, e, &[(BUSY, true), (LOWERING, true)]);
        wait(world, e, Timer::FullyLowered, "LowerDuration");
    }
}

fn wait(world: &mut World, e: Entity, t: Timer, duration: &str) {
    let Some(delay) = field(world, e, duration) else {
        tracing::error!("entities.json: Sail without {duration}");
        return;
    };
    ctx::cancel(world, e, timer(t));
    ctx::invoke(world, e, timer(t), delay);
}

fn field(world: &World, e: Entity, name: &str) -> Option<f32> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)?.as_f64().map(|v| v as f32)
}

/// port: Sail.OnFullyRaised
#[crate::probe::hit]
fn on_fully_raised(world: &mut World, e: Entity) {
    set_flags(world, e, &[(BUSY, false), (RAISING, false), (LOWERING, false), (LOWERED, false)]);
    cache_is_wind_blocked(world, e);
}

/// port: Sail.OnFullyLowered
#[crate::probe::hit]
fn on_fully_lowered(world: &mut World, e: Entity) {
    set_flags(world, e, &[(BUSY, false), (LOWERING, false), (RAISING, false), (LOWERED, true)]);
    cache_is_wind_blocked(world, e);
}

fn set_flags(world: &mut World, e: Entity, sets: &[(i32, bool)]) {
    let scope = start_set_flags(world, e, FlagsUpdateMode::SendNetworkUpdate);
    for &(flag, on) in sets {
        scope.set(world, flag, on, false);
    }
    scope.dispose(world);
}

fn cache_is_wind_blocked(world: &mut World, e: Entity) {
    let mut flags = ctx::flags(world, e);
    if flags & LOWERED == 0 {
        return;
    }
    let outside = crate::privilege::outside::is_outside(world, e);
    let changed = port::sail_cache_is_wind_blocked(&mut flags, outside, || is_location_wind_blocked(world, e));
    if changed {
        ctx::set(world, e, WIND_BLOCKED, flags & WIND_BLOCKED != 0);
    }
}

/// port: Sail.IsLocationWindBlocked — at the sail itself, which the traces ignore.
#[crate::probe::hit]
fn is_location_wind_blocked(world: &World, e: Entity) -> bool {
    use crate::math::unity::{mul, multiply_point_3x4, rotate};
    const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);
    let (Some(radius), Some(distance)) = (field(world, e, "WindBlockedCheckRadius"), field(world, e, "WindBlockedCheckDistance")) else { return false };
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    let [x, y, z, _] = rsf_unity::unity::matrix::trs(at, rot, Vec3::ONE);
    let own = Some(ctx::net_id(world, e));
    CHECK_POINTS.iter().any(|&(point, turn)| {
        let from = multiply_point_3x4(&[x, y, z], point);
        let mut hits = Vec::new();
        crate::physics::game_port::trace_all(world, from, rotate(mul(rot, turn), FORWARD), radius, distance, WIND_MASK, own, &mut hits);
        !hits.is_empty()
    })
}

/// port: Sail.ToggleColliders — which of a sail's parts are active under its flags.
#[crate::probe::hit]
pub fn keep(world: &World, e: Entity) -> Option<impl Fn(&Part) -> bool + use<>> {
    if !world.contains_resource::<crate::truth::Prefabs>() || !ctx::is(world, e, CLASS) {
        return None;
    }
    let lowered = ctx::has(world, e, LOWERED);
    Some(move |p: &Part| match p.shape {
        PartShape::Box { size, .. } if size == LOWERED_COLLIDER => lowered,
        PartShape::Box { size, .. } if size == RAISED_COLLIDER => !lowered,
        _ => true,
    })
}

/// port: Sail.OnFlagsChanged
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & LOWERED != 0 && ctx::is(world, e, CLASS) {
        crate::entity::colliders::move_colliders(world, e);
    }
}

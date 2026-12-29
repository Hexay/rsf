//! A player boat's `Sail`: raising and lowering it, its wind check and its two colliders (Sail.cs).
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
pub const LOWERED: i32 = RESERVED3;
pub const LOWERING: i32 = RESERVED12;
pub const RAISING: i32 = RESERVED13;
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
        "Sail.RotateSail" => Some(rotate_sail),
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
    #[cfg(feature = "physx")]
    if !world.contains_resource::<crate::stability::LoadingSave>() {
        crate::item_physics::physx::player_boat_sails::spawned(world, e);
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
    raise(world, rpc.target, Some(rpc.player));
    Ok(())
}

/// port: Sail.LowerSail (guards IsVisible(3), CallsPerSecond(5)).
#[crate::probe::hit]
fn lower_sail(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    lower(world, rpc.target, rpc.player);
    Ok(())
}

/// port: Sail.RotateSail(RPCMessage) — guards IsVisible(3), CallsPerSecond(5).
/// port: Sail.RotateSail(BasePlayer)
#[crate::probe::hit]
fn rotate_sail(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if !can_rotate(world, e, rpc.player) {
        return Ok(());
    }
    crate::children::parenting::turn_local(world, e, half_turn());
    cache_is_wind_blocked(world, e);
    ctx::update_now(world, e);
    let effect = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("sailRotateEffect")?.as_str().map(str::to_owned));
    if let Some(path) = effect {
        crate::combat::effects::run_on(world, &path, e, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
    Ok(())
}

/// `Quaternion.AngleAxis(180f, Vector3.up)`
fn half_turn() -> Quat {
    crate::math::unity::angle_axis(180.0, Vec3::UP)
}

/// port: Sail.CanRotate — gotcha: vanilla returns `DeployVolume.Check` as it is, which is true when
/// the turned sail's volumes are blocked, so a sail with nothing in them does not turn.
#[crate::probe::hit]
fn can_rotate(world: &mut World, e: Entity, player: Entity) -> bool {
    if is_busy(world, e) || ctx::has(world, e, LOWERED) || ctx::has(world, e, LOWERING) || !is_player_authed_on_child_entity(world, e, player, true) {
        return false;
    }
    let Some(cx) = crate::building::Cx::new(world) else { return false };
    let Some(c) = world.get::<crate::entity::Networkable>(e).and_then(|n| cx.defs.get(n.prefab_id)) else { return false };
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    crate::building::volume::check(&cx, &c, at, crate::math::unity::mul(rot, half_turn()), !(1 << c.layer), None)
}

/// port: Sail.CanBeRaised
#[crate::probe::hit]
fn can_be_raised(world: &mut World, e: Entity, player: Option<Entity>) -> bool {
    can_move(world, e, player) && ctx::has(world, e, LOWERED)
}

/// port: Sail.CanBeLowered
#[crate::probe::hit]
fn can_be_lowered(world: &mut World, e: Entity, player: Entity) -> bool {
    can_move(world, e, Some(player)) && !ctx::has(world, e, LOWERED)
}

fn can_move(world: &mut World, e: Entity, player: Option<Entity>) -> bool {
    player.is_none_or(|p| is_player_authed_on_child_entity(world, e, p, true)) && is_child_of_interactable_player_boat(world, e) && !is_busy(world, e)
}

/// port: PlayerBoat.IsChildOfInteractablePlayerBoat
#[crate::probe::port(ent = None)]
pub fn is_child_of_interactable_player_boat(world: &World, e: Entity) -> bool {
    get_parent_player_boat(world, Some(e), false).is_some_and(|boat| !is_broken(world, boat))
}

/// port: Sail.Raise(BasePlayer, bool) — not `instant`, with WaitForRaise; no player: a boat just built.
#[crate::probe::hit]
pub fn raise(world: &mut World, e: Entity, player: Option<Entity>) {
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
    #[cfg(feature = "physx")]
    crate::item_physics::physx::player_boat_sails::starts_moving(world, e, delay);
    ctx::cancel(world, e, timer(t));
    ctx::invoke(world, e, timer(t), delay);
}

pub(crate) fn field(world: &World, e: Entity, name: &str) -> Option<f32> {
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

pub(super) fn set_flags(world: &mut World, e: Entity, sets: &[(i32, bool)]) {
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

/// port: Sail.ToggleColliders — which of a sail's parts are active under its flags; all before its first run.
/// TODO(exact): without PhysX a new sail counts as toggled.
#[crate::probe::hit]
pub fn keep(world: &World, e: Entity) -> Option<impl Fn(&Part) -> bool + use<>> {
    if !world.contains_resource::<crate::truth::Prefabs>() || !ctx::is(world, e, CLASS) {
        return None;
    }
    #[cfg(feature = "physx")]
    if crate::item_physics::physx::player_boat_sails::is_fresh(world, e) {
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
    if (old ^ new) & LOWERED != 0 {
        #[cfg(feature = "physx")]
        crate::item_physics::physx::player_boat_sails::toggled(world, e);
        crate::entity::colliders::move_colliders(world, e);
    }
}

//! A player boat's `Anchor`: lowering and raising it (Anchor.cs:140-313). `PlayerBoat.Anchored`
//! (`vehicle::player_boat_anchored`) reads the flag [`LOWERED`] of the boat's anchors.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::ctx::{self, Rpc};
use super::sail::{field, is_child_of_interactable_player_boat, set_flags};
use super::Handler;
use crate::base::flags::{BUSY, ON, RESERVED3, RESERVED12, RESERVED13};
use crate::entity::flags_port::is_busy;
use crate::entity::rpc_server::RpcError;
use crate::privilege::player_boat::is_player_authed_on_child_entity;

pub const CLASS: &str = "Anchor";
const ANCHORING: i32 = ON;
pub const LOWERED: i32 = RESERVED3;
const LOWERING: i32 = RESERVED12;
const RAISING: i32 = RESERVED13;
const ROPE_MASK: i32 = 1_218_519_041;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    FullyRaised,
    FullyLowered,
}

impl Timer {
    pub const ALL: [Self; 2] = [Self::FullyRaised, Self::FullyLowered];

    pub fn method(self) -> &'static str {
        match self {
            Self::FullyRaised => "Anchor.OnFullyRaised",
            Self::FullyLowered => "Anchor.OnFullyLowered",
        }
    }
}

pub fn handler(key: &str) -> Option<Handler> {
    match key {
        "Anchor.LowerAnchor" => Some(rpc_lower),
        "Anchor.RaiseAnchor" => Some(rpc_raise),
        _ => None,
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::FullyRaised => on_fully_raised(world, e),
        Timer::FullyLowered => on_fully_lowered(world, e),
    }
}

/// port: Anchor.Load — from the disk lowered at once (`LowerAnchor(null, instant: true)`).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity) {
    if ctx::is(world, e, CLASS) && can_be_lowered(world, e, None) {
        set_flags(world, e, &[(BUSY, true), (LOWERING, true)]);
        on_fully_lowered(world, e);
    }
}

/// port: Anchor.LowerAnchor(RPCMessage) — guards IsVisible(3), CallsPerSecond(5).
/// port: Anchor.LowerAnchor(BasePlayer,bool) — not `instant`, with WaitForLower.
#[crate::probe::hit]
fn rpc_lower(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_be_lowered(world, rpc.target, Some(rpc.player)) {
        set_flags(world, rpc.target, &[(BUSY, true), (LOWERING, true)]);
        wait(world, rpc.target, Timer::FullyLowered, "LowerDuration");
    }
    Ok(())
}

/// port: Anchor.RaiseAnchor(RPCMessage) — guards IsVisible(3), CallsPerSecond(5).
#[crate::probe::hit]
fn rpc_raise(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    raise(world, rpc.target, Some(rpc.player));
    Ok(())
}

/// port: Anchor.RaiseAnchor(BasePlayer) — with WaitForRaise; no player: a boat just built.
#[crate::probe::hit]
pub fn raise(world: &mut World, e: Entity, player: Option<Entity>) {
    if can_move(world, e, player) && ctx::has(world, e, LOWERED) {
        set_flags(world, e, &[(BUSY, true), (RAISING, true)]);
        wait(world, e, Timer::FullyRaised, "RaiseDuration");
    }
}

/// port: Anchor.CanBeLowered
#[crate::probe::hit]
fn can_be_lowered(world: &mut World, e: Entity, player: Option<Entity>) -> bool {
    can_move(world, e, player) && !ctx::has(world, e, LOWERED) && can_reach_water(world, e)
}

/// What `CanBeRaised` and `CanBeLowered` ask alike.
fn can_move(world: &mut World, e: Entity, player: Option<Entity>) -> bool {
    player.is_none_or(|p| is_player_authed_on_child_entity(world, e, p, true)) && is_child_of_interactable_player_boat(world, e) && !is_busy(world, e)
}

/// port: Anchor.CanReachWater — nothing in the way of the rope from its test point down.
#[crate::probe::hit]
fn can_reach_water(world: &World, e: Entity) -> bool {
    use crate::math::unity::{multiply_point_3x4, rotate};
    let (Some(point), Some(length), Some(radius)) = (ctx::field_point(world, e, "AnchorTestPoint"), field(world, e, "RopeLength"), field(world, e, "AnchorRadius")) else {
        tracing::error!("truth: Anchor without its test point or rope");
        return false;
    };
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    let [x, y, z, _] = rsf_unity::unity::matrix::trs(at, rot, Vec3::ONE);
    let from = multiply_point_3x4(&[x, y, z], point);
    let down = rotate(rot, Vec3::UP) * -1.0;
    crate::physics::game_port::line_of_sight_radius_unpadded(world, from, from + down * length, ROPE_MASK, radius, None)
}

fn wait(world: &mut World, e: Entity, t: Timer, duration: &str) {
    let Some(delay) = field(world, e, duration) else {
        tracing::error!("entities.json: Anchor without {duration}");
        return;
    };
    ctx::cancel(world, e, super::Timer::Anchor(t));
    ctx::invoke(world, e, super::Timer::Anchor(t), delay);
}

/// port: Anchor.OnFullyLowered
#[crate::probe::hit]
fn on_fully_lowered(world: &mut World, e: Entity) {
    set_flags(world, e, &[(BUSY, false), (LOWERING, false), (LOWERED, true)]);
    on_raised_or_lowered(world, e);
}

/// port: Anchor.OnFullyRaised
#[crate::probe::hit]
fn on_fully_raised(world: &mut World, e: Entity) {
    set_flags(world, e, &[(BUSY, false), (RAISING, false), (LOWERED, false)]);
    on_raised_or_lowered(world, e);
}

/// `Anchor.OnRaisedOrLowered` with `RefreshAnchoring`: both ends of a move have neither LOWERING nor RAISING set.
fn on_raised_or_lowered(world: &mut World, e: Entity) {
    let lowered = ctx::has(world, e, LOWERED);
    set_flags(world, e, &[(ANCHORING, lowered)]);
    if let Some(boat) = crate::children::parent_of(world, e).filter(|&p| ctx::is(world, p, "PlayerBoat")) {
        crate::vehicle::player_boat_anchored::on_anchored_changed(world, boat);
    }
}

//! `ThrownBoomerang`: straight out for `secondsUntilStartArc` (`ServerProjectile`, `boomerang_hit`), then
//! along an arc back to the thrower, every frame, until it is caught.
//! TODO(exact): `GetNetworkTime` is `Time.fixedTime`; `flight::moved` stamps its positions `Time.time`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::boomerang::{active, has_thrown, set_has_thrown, state};
use super::flight::{Body, set_pose};
use crate::deployable::ctx::{self, Args};
use crate::entity::base_misc_port::creator_entity;
use crate::entity::bounds::{StoredRotation, position, transform_rotation};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::{cancel, invoke, invoke_repeating, rearm};
use crate::entity::{Networkable, player_flags};
use crate::item::Ownership;
use crate::math::mathf::{clamp01, pow};
use crate::math::unity::{
    FORWARD, add_v, cross_v, distance_v, div_v, eq_v, look_rotation, move_towards_v, normalized_v, rotate, scale_v, slerp, sub_v,
};
use crate::truth::boomerang::BoomerangFields;

pub const DO_BOOMERANG_MOVE: &str = "ThrownBoomerang.DoBoomerangMove";
pub const CHECK_RETURN_TO_HAND: &str = "ThrownBoomerang.CheckReturnToHand";
pub const LATE_RPC: &str = "ThrownBoomerang.LateRPC";

const CATCH_DISTANCE: f32 = 1.5;
const HOMING_TO_PLAYER_DISTANCE: f32 = 6.0;
const DOWN: Vec3 = rsf_physics::v3(0.0, -1.0, 0.0);
/// The arc's middle, this far to the side.
const ARC_WIDTH: f32 = 15.0;

/// A thrown boomerang's own fields.
#[derive(Debug, Clone, Default)]
pub(crate) struct Flight {
    last_move_direction: Vec3,
    gravity_velocity: Vec3,
    calculated: bool,
    return_timer: f32,
    start: Vec3,
    mid: Vec3,
    end: Vec3,
    pub(super) spawn: Vec3,
    /// `originEntityItem`
    pub(super) origin: Option<Entity>,
    /// `ItemOwnership`; `None`: the default share.
    pub(super) ownership: Option<Ownership>,
    pub(super) condition: f32,
}

fn fields(world: &World, e: Entity) -> Option<BoomerangFields> {
    ctx::prefab(world, e)?.fields.boomerang.clone()
}

/// port: ThrownBoomerang.ServerInit — thrown by `creator`, whose explosives.json entry exists.
#[crate::probe::hit]
pub(super) fn server_init(world: &mut World, e: Entity, creator: Entity) {
    let (Some(at), Some(f)) = (position(world, e), fields(world, e)) else { return };
    let mut flight = Flight { spawn: at, ..Flight::default() };
    let speed = super::boomerang_hit::projectile(world, e).map_or(0.0, |p| p.0.speed);
    let forward = rotate(transform_rotation(world, e), FORWARD);
    let body = Body::new(world, e, scale_v(forward, speed));
    world.entity_mut(e).insert(body);
    invoke_repeating(world, e, Invoke::DoBoomerangMove, f.seconds_until_start_arc, 0.0);
    crate::entity::state_port::set_owner_id(world, e, ctx::userid(world, creator));
    if let Some((item, held)) = active(world, creator) {
        flight.origin = held;
        flight.ownership = take_ownership_share(world, creator, item.uid);
    }
    let mut flights = std::mem::take(&mut state(world).flights);
    flights.retain(|&e, _| world.get::<Networkable>(e).is_some());
    flights.insert(e, flight);
    state(world).flights = flights;
    invoke(world, e, Invoke::BoomerangLateRpc, 0.1);
    invoke_repeating(world, e, Invoke::CheckReturnToHand, f.seconds_until_start_arc, 0.0);
}

/// port: Item.TakeOwnershipShare
#[crate::probe::hit]
fn take_ownership_share(world: &mut World, player: Entity, uid: u64) -> Option<Ownership> {
    let mut inv = world.get_mut::<crate::entity::inventory::PlayerInventory>(player)?;
    let (c, i) = inv.containers.find(uid)?;
    let shares = inv.containers.0[c].items[i].ownership.as_mut()?;
    let first = shares.first_mut()?;
    first.amount -= 1;
    let taken = first.clone();
    if taken.amount <= 0 {
        shares.remove(0);
    }
    Some(taken)
}

/// port: ThrownBoomerang.LateRPC
#[crate::probe::hit]
pub fn late_rpc(world: &mut World, e: Entity) {
    let Some(creator) = creator_entity(world, e) else { return };
    if let Some((item, Some(_))) = active(world, creator) {
        ctx::rpc_player(world, e, creator, "SetClientPlayer", Args::new().u64(item.uid));
    }
}

/// port: ThrownBoomerang.IsValidPlayer
#[crate::probe::hit]
fn is_valid_player(world: &World, p: Entity) -> bool {
    world.get_entity(p).is_ok() && !crate::combat::state::is_dead(world, p) && !player_flags::is_sleeping(world, p)
}

/// port: FakePhysicsRope.GetRationalBezierPoint — every weight 1.
#[crate::probe::hit]
fn get_rational_bezier_point(p0: Vec3, p1: Vec3, p2: Vec3, t: f32) -> Vec3 {
    let left = 1.0 - t;
    let num = pow(left, 2.0) + 2.0 * left * t + pow(t, 2.0);
    let middle = scale_v(scale_v(scale_v(p1, 2.0), left), t);
    div_v(add_v(add_v(scale_v(p0, pow(left, 2.0)), middle), scale_v(p2, pow(t, 2.0))), num)
}

/// The arc's middle: half way, `ARC_WIDTH` to the side of the way back.
fn arc_middle(start: Vec3, end: Vec3) -> Vec3 {
    let side = cross_v(Vec3::UP, normalized_v(sub_v(end, start)));
    add_v(div_v(add_v(start, end), 2.0), scale_v(side, ARC_WIDTH))
}

/// port: ThrownBoomerang.DoBoomerangMove
#[crate::probe::hit]
pub fn do_boomerang_move(world: &mut World, e: Entity) {
    rearm(world, e, Invoke::DoBoomerangMove, 0.0);
    let (Some(def), Some(at)) = (fields(world, e), position(world, e)) else { return };
    let Some(mut f) = state(world).flights.get(&e).cloned() else { return };
    let dt = super::fishing::bobber::delta(world);
    if !f.calculated {
        f.return_timer = 0.0;
        f.start = at;
        f.end = add_v(f.spawn, scale_v(Vec3::UP, 1.2));
        f.mid = arc_middle(f.start, f.end);
        f.calculated = true;
    }
    let creator = creator_entity(world, e).filter(|&p| is_valid_player(world, p));
    if let Some(p) = creator.and_then(|p| position(world, p)).filter(|&p| distance_v(p, f.spawn) <= HOMING_TO_PLAYER_DISTANCE) {
        f.end = add_v(p, scale_v(Vec3::UP, 1.5));
        f.mid = arc_middle(f.start, f.end);
    }
    let part = f.return_timer / def.time_to_return_on_arc;
    let mut to = get_rational_bezier_point(f.start, f.mid, f.end, clamp01(part));
    if part >= 1.0 {
        f.gravity_velocity = add_v(f.gravity_velocity, scale_v(scale_v(DOWN, 9.81), dt));
        f.last_move_direction = add_v(f.last_move_direction, scale_v(f.gravity_velocity, dt));
        to = add_v(at, f.last_move_direction);
    } else if part > 0.95 {
        to = add_v(to, scale_v(DOWN, 0.03));
    }
    let step = sub_v(to, at);
    if !eq_v(step, Vec3::ZERO) {
        if let Some(mut b) = world.get_mut::<Body>(e) {
            b.velocity = step;
        }
        let q = slerp(transform_rotation(world, e), look_rotation(normalized_v(step), Vec3::UP), dt * 2.0);
        let stored = StoredRotation::new(q);
        set_pose(world, e, at, Some(stored.euler.into()));
        world.entity_mut(e).insert(stored);
    }
    set_pose(world, e, move_towards_v(at, to, dt * def.lerp_speed), None);
    if part <= 1.0 {
        f.last_move_direction = step;
    }
    f.return_timer += dt;
    state(world).flights.insert(e, f);
}

/// `shouldMoveProjectile`: until the way back starts.
pub(super) fn moves_itself(world: &World, e: Entity) -> bool {
    let index = world.resource::<crate::entity::NetIndex>();
    index.1.boomerangs.flights.get(&e).is_none_or(|f| !f.calculated)
}

/// port: ThrownBoomerang.CheckReturnToHand
#[crate::probe::hit]
pub fn check_return_to_hand(world: &mut World, e: Entity) {
    rearm(world, e, Invoke::CheckReturnToHand, 0.0);
    let Some(creator) = creator_entity(world, e).filter(|&p| is_valid_player(world, p)) else { return };
    let (Some(at), Some(player)) = (position(world, e), position(world, creator)) else { return };
    if distance_v(player, at) > CATCH_DISTANCE {
        return;
    }
    let Some((_, Some(w))) = active(world, creator) else { return };
    let origin = state(world).flights.get(&e).and_then(|f| f.origin);
    if has_thrown(world, w) && origin == Some(w) {
        set_has_thrown(world, w, false);
        kill_thrown_boomerang(world, e);
    }
}

/// port: ThrownBoomerang.KillThrownBoomerang
#[crate::probe::hit]
fn kill_thrown_boomerang(world: &mut World, e: Entity) {
    cancel(world, e, Invoke::CheckReturnToHand);
    state(world).flights.remove(&e);
    crate::entity::kill::kill(world, e);
}

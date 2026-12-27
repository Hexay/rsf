//! `BaseFishingRod.CatchProcess`: what ends a line while it waits, and the bite.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::fight::fight;
use super::position::line_of_sight;
use super::{CatchState, FailReason, MAX_CAST_DISTANCE, current_bobber, fishing_mut, lookup, owner, reset_line, rod_mut};
use crate::base::flags::RESERVED1;
use crate::deployable::ctx::{Args, now, rpc_group};
use crate::entity::bounds::{eyes_position, position};
use crate::entity::flags_port::{FlagsUpdateMode, start_set_flags};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::rearm;
use crate::entity::player_flags::{has_player_flag, pf::SLEEPING};
use crate::entity::{Networkable, player_eyes};
use crate::math::unity::{angle_v, distance_v, normalized_v, sub_v};
use crate::truth::ItemDefinitions;

pub const SIGHT_MASK: i32 = 1_084_293_377;

/// `Server_RequestCast`'s `catchTime`: seconds until the bite. Each step is a `TimeUntil` there and back.
pub fn bite_delay(world: &mut World, lure: i32, fish: Option<i32>) -> f32 {
    let t = now(world);
    let until = |v: f32| (t + v) - t;
    let immediate = crate::conn::convars::flag(world, "basefishingrod.immediatehook", false);
    let roll = if immediate { 0.0 } else { crate::rand::range(world, "BaseFishingRod.Server_RequestCast", 10.0, 20.0) };
    let wait = fish
        .and_then(|f| world.resource::<ItemDefinitions>().get(f)?.fishable.as_ref().map(|f| f.catch_wait_time_multiplier))
        .unwrap_or(1.0);
    let bait = lookup::bait(world, lure).map_or(0.0, |b| b.bait_value);
    let val = rsf_ai::math::remap_clamped(bait, 0.0, 20.0, 1.0, 10.0);
    (until(until(roll) * wait) - val).clamp(3.0, 20.0)
}

/// port: BaseFishingRod.CatchProcess
#[crate::probe::hit]
pub fn catch_process(world: &mut World, rod: Entity) {
    rearm(world, rod, Invoke::CatchProcess, 0.0);
    let r = rod_mut(world, rod);
    if !r.in_queue {
        r.in_queue = true;
        // a recast clears `inQueue` of a rod still queued; `ObjectWorkQueue.Add` refuses it
        let queue = &mut fishing_mut(world).queue;
        if !queue.contains(&rod) {
            queue.push(rod);
        }
    }
}

/// `ServerMgr.Update`'s `updateFishingRodQueue.RunQueue(1.0)`, drained whole.
pub fn run_queue(world: &mut World) {
    for rod in std::mem::take(&mut fishing_mut(world).queue) {
        if world.get::<Networkable>(rod).is_some() {
            process_budgeted(world, rod);
        }
    }
}

/// port: BaseFishingRod.CatchProcessBudgeted — TODO(exact): a `FallbackFish` on the line (`fight::fight_frame`).
#[crate::probe::hit]
fn process_budgeted(world: &mut World, rod: Entity) {
    rod_mut(world, rod).in_queue = false;
    match line(world, rod) {
        Err(reason) => reset_line(world, rod, reason),
        Ok(_) if rod_mut(world, rod).state == CatchState::Waiting => bite(world, rod),
        Ok(line) => fight(world, rod, &line),
    }
}

/// A line that is still out.
pub struct Line {
    pub player: Entity,
    /// The player's position.
    pub at: Vec3,
    pub bobber: Entity,
    /// The bobber's position.
    pub end: Vec3,
    /// Flat, before this frame's movement.
    pub distance: f32,
}

/// `CatchProcessBudgeted`'s checks before its state.
fn line(world: &mut World, rod: Entity) -> Result<Line, FailReason> {
    let up = |w: &World, p: Entity| {
        !has_player_flag(w, p, SLEEPING) && !crate::combat::wounded::is_wounded(w, p) && !crate::combat::state::is_dead(w, p)
    };
    let (Some(player), Some(bobber)) = (owner(world, rod).filter(|&p| up(world, p)), current_bobber(world, rod)) else {
        return Err(FailReason::UserRequested);
    };
    let at = position(world, player).unwrap_or_default();
    let bob = position(world, bobber).unwrap_or_default();
    let flat = |v: Vec3| Vec3 { y: 0.0, ..v };
    let angle = angle_v(normalized_v(sub_v(flat(bob), flat(at))), flat(player_eyes::head_forward(world, player)));
    let distance = distance_v(at, Vec3 { y: at.y, ..bob });
    if angle > if distance > 1.2 { 60.0 } else { 180.0 } {
        return Err(FailReason::BadAngle);
    }
    let t = now(world);
    if distance > 1.2 && t - rod_mut(world, rod).last_sight_check > 0.4 {
        if !line_of_sight(world, eyes_position(world, player), bob, SIGHT_MASK) {
            return Err(FailReason::Obstructed);
        }
        rod_mut(world, rod).last_sight_check = t;
    }
    if distance_v(at, bob) > MAX_CAST_DISTANCE * 2.0 {
        return Err(FailReason::TooFarAway);
    }
    if distance_v(rod_mut(world, rod).player_start, at) > 1.0 {
        return Err(FailReason::PlayerMoved);
    }
    Ok(Line { player, at, bobber, end: bob, distance })
}

fn bite(world: &mut World, rod: Entity) {
    let t = now(world);
    if rod_mut(world, rod).catch_time - t >= 0.0 {
        return;
    }
    rpc_group(world, rod, "Client_HookedSomething", Args::new());
    let r = rod_mut(world, rod);
    r.state = CatchState::Catching;
    r.next_change = t;
    r.hooked_at = t;
    r.strain = 0.0;
    if let Some(b) = current_bobber(world, rod) {
        let scope = start_set_flags(world, b, FlagsUpdateMode::SendNetworkUpdate);
        scope.set(world, RESERVED1, true, false);
        scope.dispose(world);
    }
}

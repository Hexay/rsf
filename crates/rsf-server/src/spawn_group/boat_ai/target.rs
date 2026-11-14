//! BoatAI's `ActiveTarget` (`PointTarget` / `PlayerTarget`), its think and the pursuit of a
//! player (`RunThink`, `FindClosestPlayerTarget`, `PursuePlayer`, `SetMoveCommand`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::states::{self, State};
use super::{Brain, ai_pos, coordination as co, pose};
use crate::entity::player::{Player, flags as player_flags};
use crate::math::unity;

/// `IAITarget`.
#[derive(Debug, Clone)]
pub enum Target {
    Point { pos: Vec3, radius: f32 },
    Player { ply: Entity, stay_close: bool, last_los: f32 },
}

impl Target {
    /// `IAITarget.Position` — a player's stands off 15 m (`StayClose`) or 55 m towards the boat.
    pub fn position(&self, world: &World, boat: Entity) -> Option<Vec3> {
        match *self {
            Target::Point { pos, .. } => Some(pos),
            Target::Player { ply, stay_close, .. } => {
                world.get_entity(ply).ok()?;
                let anchor = crate::entity::bounds::parent_entity(world, ply).unwrap_or(ply);
                let p = pose(world, anchor).0;
                let away = unity::normalized_v(pose(world, boat).0 - p);
                Some(p + away * if stay_close { 15.0 } else { 55.0 })
            }
        }
    }

    /// `IAITarget.IsReached`
    pub fn is_reached(&self, boat_ai: Vec3) -> bool {
        match *self {
            Target::Point { pos, radius } => unity::magnitude(boat_ai - pos) <= radius,
            Target::Player { .. } => false,
        }
    }
}

fn now(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

/// port: BoatAI.HasValidPursuit (`PlayerTarget.IsValid` refreshes its line-of-sight time)
#[crate::probe::hit]
pub fn valid(world: &mut World, boat: Entity, b: &mut Brain) -> bool {
    let Some(t) = b.target.clone() else { return false };
    let Target::Player { ply, last_los, .. } = t else { return true };
    if t.position(world, boat).is_none() || !player_valid(world, ply) || !in_range(world, boat, ply, b.fields.search_range * 1.5) {
        return false;
    }
    let (p, me) = (pose(world, ply).0, ai_pos(world, b));
    if (p.y - me.y).abs() > 30.0 || p.y < 12.0 || super::context::distance_2d(p, me) >= b.fields.search_range {
        return false;
    }
    let t_now = now(world);
    if line_of_sight(world, boat, ply) {
        if let Some(Target::Player { last_los, .. }) = &mut b.target {
            *last_los = t_now;
        }
    } else if t_now - last_los > 10.0 {
        return false;
    }
    true
}

/// port: BoatAI.IsPlayerTargetValid — Check.IsValidAttackTarget, then not over land. Gotcha:
/// `InSafeZone` and `SimpleAIMemory.PlayerIgnoreList` are not ported.
#[crate::probe::hit]
pub fn player_valid(world: &World, ply: Entity) -> bool {
    let Some(p) = world.get::<Player>(ply) else { return false };
    if crate::npc::is(world, ply) || crate::combat::state::is_dead(world, ply) || p.has(player_flags::SLEEPING) {
        return false;
    }
    let at = pose(world, ply).0;
    world.resource::<crate::world::WorldInfo>().height.height(at.x, at.z) <= rsf_physics::water::OCEAN_LEVEL
}

/// port: BoatAI.IsPlayerInRange
#[crate::probe::hit]
fn in_range(world: &World, boat: Entity, ply: Entity, range: f32) -> bool {
    unity::sqr_magnitude(pose(world, ply).0 - pose(world, boat).0) <= range * range
}

/// port: BoatAI.HasLineOfSightToPlayer
#[crate::probe::hit]
fn line_of_sight(world: &World, boat: Entity, ply: Entity) -> bool {
    let eyes = crate::entity::bounds::eyes_position(world, ply);
    let Some(ph) = world.get_resource::<crate::physics::Physics>() else { return true };
    ph.game().line_of_sight(pose(world, boat).0, eyes, 153_092_352, 0.0, 0.0, None)
}

/// port: BoatAI.RunThink — every `_thinkTime`, an auto-pursuer without a player pursuit takes
/// the closest valid player.
#[crate::probe::hit]
pub fn run_think(world: &mut World, boat: Entity, b: &mut Brain) {
    let t = now(world);
    if t - b.thought < b.fields.think_time {
        return;
    }
    b.thought = t;
    let has_player = matches!(b.target, Some(Target::Player { .. }));
    if b.fields.auto_pursue && (!valid(world, boat, b) || !has_player)
        && let Some(ply) = find_closest(world, boat, b)
    {
        pursue(world, boat, b, ply, true);
    }
}

/// port: BoatAI.FindClosestPlayerTarget — `Query.Server.GetPlayersInSphere` over every player.
#[crate::probe::hit]
fn find_closest(world: &mut World, boat: Entity, b: &Brain) -> Option<Entity> {
    let at = pose(world, boat).0;
    let range = b.fields.search_range;
    let players: Vec<Entity> = crate::entity::net_cached::with_query::<Entity, With<Player>, _>(world, |q, w| q.iter(w).collect());
    let mut best = (f32::MAX, None);
    for ply in players {
        let p = pose(world, ply).0;
        if unity::magnitude(p - at) > range || !player_valid(world, ply) || !in_range(world, boat, ply, range) || p.y < -5.0 || co::claimed_by_other_group(world, b, ply) {
            continue;
        }
        let d = unity::sqr_magnitude(p - at);
        if d < best.0 {
            best = (d, Some(ply));
        }
    }
    best.1
}

/// port: BoatAI.PursuePlayer — the group members follow (`applyToGroup`).
#[crate::probe::hit]
pub fn pursue(world: &mut World, boat: Entity, b: &mut Brain, ply: Entity, apply_to_group: bool) {
    if !b.setup || !player_valid(world, ply) || !in_range(world, boat, ply, b.fields.search_range) {
        return;
    }
    if let Some(Target::Player { ply: old, .. }) = b.target {
        co::release_claim(world, boat, old);
    }
    let stay_close = co::try_claim(world, boat, ply);
    set_move_command(world, boat, b, Target::Player { ply, stay_close, last_los: now(world) });
    if !(b.group != -1 && apply_to_group) {
        return;
    }
    for other in co::group_members(world, b.group) {
        if other != boat {
            super::with_brain(world, other, |w, ob| pursue(w, other, ob, ply, false));
        }
    }
}

/// port: BoatAI.SetMoveCommand — a stay-close player target rams at `Random.value >= 0.8`.
/// Gotcha: the scientists' think mode and the mounted weapons' extra target are not ported.
#[crate::probe::hit]
pub fn set_move_command(world: &mut World, boat: Entity, b: &mut Brain, t: Target) {
    let stay_close = matches!(t, Target::Player { stay_close: true, .. });
    b.target = Some(t);
    if !b.setup {
        return;
    }
    if stay_close && crate::rand::value(world, "BoatAI.SetMoveCommand") >= 0.8 {
        return states::switch(world, boat, b, State::Ram);
    }
    states::switch(world, boat, b, State::Seek);
}

/// port: BoatAI.ClearCurrentTarget
#[crate::probe::hit]
pub fn clear(world: &mut World, boat: Entity, b: &mut Brain) {
    if let Some(Target::Player { ply, .. }) = b.target {
        co::release_claim(world, boat, ply);
    }
    b.sleepy = now(world);
    b.target = None;
}

/// port: BoatAI.TargetCheck (InvokeRandomized every 5 ± 0.1 s)
#[crate::probe::hit]
pub fn target_check(world: &mut World, boat: Entity) {
    super::with_brain(world, boat, |w, b| {
        if b.target.is_some() && !valid(w, boat, b) {
            clear(w, boat, b);
        }
    });
}

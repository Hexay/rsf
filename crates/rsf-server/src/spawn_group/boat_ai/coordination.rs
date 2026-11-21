//! `BoatAICoordination`: the registered boats, their groups and the player claims (keyed by the
//! seat a mounted player sits on), plus the group cohesion pull.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::target::{self, Target};
use super::{Brain, ai_pos, context::distance_2d, with_brain};
use crate::math::unity;

/// Boats by their BoatAI's state (ours keys every map by the boat).
#[derive(Resource, Debug, Default)]
pub struct Coordination {
    active: Vec<Entity>,
    claims: Vec<(Entity, Entity)>,
    groups: HashMap<i32, Vec<Entity>>,
    next_group: i32,
}

fn co(world: &mut World) -> Mut<'_, Coordination> {
    world.get_resource_or_insert_with(|| Coordination { next_group: 1, ..Default::default() })
}

/// port: BoatAICoordination.WipeCoordination — the deep sea's close: no boats, claims or
/// groups; group ids restart at 1.
#[crate::probe::hit]
pub fn wipe_coordination(world: &mut World) {
    // absent = never used: `co` creates it wiped (no new resource here: query order)
    if let Some(mut c) = world.get_resource_mut::<Coordination>() {
        *c = Coordination { next_group: 1, ..Default::default() };
    }
}

/// port: BoatAICoordination.GetNextGroupId
#[crate::probe::hit]
pub fn next_group(world: &mut World) -> i32 {
    let mut c = co(world);
    c.next_group += 1;
    c.next_group - 1
}

/// port: BoatAICoordination.Register
#[crate::probe::hit]
pub fn register(world: &mut World, boat: Entity) {
    let mut c = co(world);
    if !c.active.contains(&boat) {
        c.active.push(boat);
    }
}

/// port: BoatAICoordination.Unregister
#[crate::probe::hit]
pub fn unregister(world: &mut World, boat: Entity) {
    let mut c = co(world);
    c.active.retain(|&b| b != boat);
    c.claims.retain(|&(_, b)| b != boat);
}

/// port: BoatAICoordination.AddToGroup (OnGroupChanged sets the group on the brain)
#[crate::probe::hit]
pub fn add_to_group(world: &mut World, boat: Entity, b: &mut Brain, group: i32) {
    let mut c = co(world);
    let g = c.groups.entry(group).or_default();
    if !g.contains(&boat) {
        g.push(boat);
    }
    b.group = group;
    super::load::set_group(world, b.ai, group);
}

/// port: BoatAICoordination.RemoveFromGroup
#[crate::probe::hit]
pub fn remove_from_group(world: &mut World, boat: Entity, b: &mut Brain) {
    let mut c = co(world);
    let Some(g) = c.groups.get_mut(&b.group).filter(|g| g.contains(&boat)) else { return };
    g.retain(|&x| x != boat);
    b.group = -1;
    super::load::set_group(world, b.ai, -1);
}

pub fn group_members(world: &mut World, group: i32) -> Vec<Entity> {
    co(world).groups.get(&group).cloned().unwrap_or_default()
}

/// port: BoatAICoordination.GetClaimEntity — the seat of a mounted player.
#[crate::probe::hit]
fn claim_entity(world: &World, ply: Entity) -> Option<Entity> {
    world.get_entity(ply).ok()?;
    Some(world.get::<crate::vehicle::mount::Mounted>(ply).map_or(ply, |m| m.seat))
}

/// port: BoatAICoordination.TryClaimTarget
#[crate::probe::hit]
pub fn try_claim(world: &mut World, boat: Entity, ply: Entity) -> bool {
    let Some(k) = claim_entity(world, ply) else { return false };
    let mut c = co(world);
    if c.claims.iter().any(|&(e, _)| e == k) {
        return false;
    }
    c.claims.push((k, boat));
    true
}

/// port: BoatAICoordination.ReleaseClaim — then the first other registered boat after the same
/// player takes over (`OnTargetClaimAvailable`).
#[crate::probe::hit]
pub fn release_claim(world: &mut World, boat: Entity, ply: Entity) {
    let Some(k) = claim_entity(world, ply) else { return };
    let mut c = co(world);
    let Some(i) = c.claims.iter().position(|&(e, b)| e == k && b == boat) else { return };
    c.claims.remove(i);
    let active = c.active.clone();
    let free = active.into_iter().find(|&other| {
        other != boat && world.get::<Brain>(other).is_some_and(|ob| matches!(ob.target, Some(Target::Player { ply: p, .. }) if p == ply))
    });
    if let Some(other) = free {
        with_brain(world, other, |w, ob| {
            if matches!(ob.target, Some(Target::Player { ply: p, .. }) if p == ply) {
                target::pursue(w, other, ob, ply, true);
            }
        });
    }
}

/// port: BoatAICoordination.IsTargetClaimedByAnotherGroup
#[crate::probe::hit]
pub fn claimed_by_other_group(world: &mut World, b: &Brain, ply: Entity) -> bool {
    let Some(k) = claim_entity(world, ply) else { return false };
    let Some(owner) = co(world).claims.iter().find(|&&(e, _)| e == k).map(|&(_, o)| o) else { return false };
    world.get::<Brain>(owner).map_or(-1, |o| o.group) != b.group
}

/// port: BoatAI.MaintainGroupCohesion — towards the other members' mean beyond 30 m.
#[crate::probe::hit]
pub fn maintain_cohesion(world: &mut World, boat: Entity, b: &mut Brain) {
    if b.group == -1 {
        return;
    }
    let members = group_members(world, b.group);
    if members.len() <= 1 {
        return;
    }
    let others: Vec<_> = members.into_iter().filter(|&m| m != boat).filter_map(|m| world.get::<Brain>(m).map(|ob| ai_pos(world, ob))).collect();
    if others.is_empty() {
        return;
    }
    let sum = others.iter().fold(rsf_physics::Vec3::ZERO, |a, &p| a + p);
    let mean = sum * (1.0 / others.len() as f32);
    let me = ai_pos(world, b);
    if distance_2d(me, mean) > 30.0 {
        let mut dir = unity::normalized_v(mean - me);
        dir.y = 0.0;
        b.ctx.interest(dir, 0.25, 1);
    }
}

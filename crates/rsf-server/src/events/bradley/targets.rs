//! The Bradley's target list: `UpdateTargetList` (players within `searchRange` that pass
//! `VisibilityTest`, forgotten after `memoryDuration`, sorted by `GetPriorityScore`),
//! `UpdateTargetVisibilities`, `AddOrUpdateTarget` (attackers).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::data::BradleyData;
use super::path::distance;
use super::{Bradley, Target, time, wide};
use crate::entity::player::Player;
use crate::math::dotnet_sort;
use crate::math::mathf::inverse_lerp_exact;
use crate::math::unity::normalized_v;

/// `BradleyAPC.sightUpdateRate`
pub(super) const SIGHT_UPDATE_RATE: f32 = 0.5;
/// `SphereCast` mask between the turret and a target's eyes.
const SIGHT_MASK: i32 = 10_551_297;
/// `Vis.Entities` mask of `UpdateTargetList`.
const PLAYER_MASK: i32 = 133_120;

/// port: BradleyAPC.TargetInfo.IsVisible
#[crate::probe::hit(vector = super::vector::is_visible)]
pub fn is_visible(t: &Target, now: f32) -> bool {
    t.last_seen_time != -1.0 && now - t.last_seen_time < SIGHT_UPDATE_RATE * 2.0
}

/// port: BradleyAPC.TargetInfo.IsValid (`entity != null`: destroyed is null)
#[crate::probe::hit]
pub fn is_valid(world: &World, t: &Target) -> bool {
    world.get_entity(t.entity).is_ok()
}

fn pos(world: &World, e: Entity) -> PVec3 {
    crate::entity::bounds::position(world, e).unwrap_or_default()
}

/// A player the Bradley may target (vanilla's NPC, dead, ignore-list and safe-zone filters).
fn targetable(world: &World, e: Entity) -> bool {
    let safe = crate::world::safe_zone_trigger::in_safe_zone(world, e) && !crate::combat::state::is_hostile(world, e);
    noticed(world, e) && !crate::combat::state::is_dead(world, e) && !safe
}

/// A real player that neither `ai.ignoreplayers` nor the ignore list hides.
fn noticed(world: &World, e: Entity) -> bool {
    use crate::npc::ignored;
    world.get::<Player>(e).is_some() && !crate::npc::is(world, e) && !ignored::all_players(world) && !ignored::contains(world, e)
}

/// port: BradleyAPC.VisibilityTest
#[crate::probe::hit]
pub fn visibility_test(world: &mut World, me: Entity, b: &Bradley, ent: Entity) -> bool {
    if world.get_entity(ent).is_err() {
        return false;
    }
    let view = world.resource::<BradleyData>().f("viewDistance", 100.0);
    if !(distance(pos(world, ent), b.pos) < view) {
        return false;
    }
    let seen = line_of_sight(world, me, b, ent);
    crate::plugins::interact_hooks::answer(world, rsf_plugins::Hook::CanBradleyApcTarget, me, ent).unwrap_or(seen)
}

fn line_of_sight(world: &World, me: Entity, b: &Bradley, ent: Entity) -> bool {
    if world.get::<Player>(ent).is_none() {
        return crate::entity::guards::is_visible_from(world, me, crate::entity::bounds::center_point(world, ent), f32::INFINITY);
    }
    let turret = super::turret::world_position(world, b, "mainTurret");
    let eyes = crate::entity::bounds::eyes_position(world, ent);
    let feet = pos(world, ent) + v3(0.0, 0.1, 0.0);
    let visible = |from: PVec3| crate::entity::guards::visible_from(world, me, from, turret, f32::INFINITY);
    (visible(eyes) || visible(feet)) && crate::events::heli::flight::sphere_cast(world, turret, normalized_v(eyes - turret), 0.05, distance(eyes, turret), SIGHT_MASK).is_none()
}

/// port: BradleyAPC.TargetInfo.GetPriorityScore
#[crate::probe::hit]
fn priority_score(world: &World, b: &Bradley, t: &Target, now: f32) -> f32 {
    if world.get::<Player>(t.entity).is_none() {
        return 0.0;
    }
    let near = (1.0 - wide(inverse_lerp_exact(10.0, 80.0, distance(pos(world, t.entity), b.pos)))) as f32 * 50.0;
    let held = crate::entity::holster::held_hostile_score(world, t.entity);
    let threat = (wide(inverse_lerp_exact(4.0, 20.0, held)) * 100.0) as f32;
    let recent = (wide(inverse_lerp_exact(10.0, 3.0, now - t.last_seen_time)) * 100.0) as f32;
    let dmg = (wide(inverse_lerp_exact(0.0, 100.0, t.damage)) * 50.0) as f32;
    (wide(near) + wide(threat) + wide(dmg) + wide(recent)) as f32
}

/// port: BradleyAPC.UpdateTargetList
#[crate::probe::hit]
pub fn update_target_list(world: &mut World, e: Entity, b: &mut Bradley) {
    let now = time(world);
    let range = world.resource::<BradleyData>().f("searchRange", 50.0);
    for p in crate::weapons::explosive::radius::vis_entities(world, b.pos, range, PLAYER_MASK) {
        if !targetable(world, p) || !visibility_test(world, e, b, p) {
            continue;
        }
        match b.targets.iter_mut().find(|t| t.entity == p) {
            Some(t) => t.last_seen_time = now,
            None => b.targets.push(Target { entity: p, last_seen_time: now, last_seen_position: PVec3::ZERO, damage: 0.0 }),
        }
    }
    let memory = world.resource::<BradleyData>().f("memoryDuration", 45.0);
    b.targets.retain(|t| world.get_entity(t.entity).is_ok() && !(now - t.last_seen_time > memory) && targetable(world, t.entity));
    let scores: Vec<(Entity, f32)> = b.targets.iter().map(|t| (t.entity, priority_score(world, b, t, now))).collect();
    let score = |e: Entity| scores.iter().find(|s| s.0 == e).map_or(0.0, |s| s.1);
    dotnet_sort::sort_by(&mut b.targets, |a, c| score(c.entity).partial_cmp(&score(a.entity)).unwrap_or(std::cmp::Ordering::Equal));
    if !b.targets.is_empty() {
        super::scientists::valid_target(world, e);
    }
}

/// port: BradleyAPC.UpdateTargetVisibilities
#[crate::probe::hit]
pub fn update_target_visibilities(world: &mut World, e: Entity, b: &mut Bradley) {
    let now = time(world);
    for i in 0..b.targets.len() {
        let t = b.targets[i].entity;
        if is_valid(world, &b.targets[i]) && visibility_test(world, e, b, t) {
            b.targets[i].last_seen_time = now;
            b.targets[i].last_seen_position = pos(world, t);
        }
    }
}

/// port: BradleyAPC.AddOrUpdateTarget — players only; a new one seen a second ago.
#[crate::probe::hit]
pub fn add_or_update_target(world: &World, b: &mut Bradley, ent: Entity, at: PVec3, damage: f32) {
    if !noticed(world, ent) {
        return;
    }
    let now = time(world);
    let i = match b.targets.iter().position(|t| t.entity == ent) {
        Some(i) => i,
        None => {
            b.targets.push(Target { entity: ent, last_seen_time: (wide(now) - 1.0) as f32, last_seen_position: PVec3::ZERO, damage: 0.0 });
            b.targets.len() - 1
        }
    };
    b.targets[i].last_seen_position = at;
    b.targets[i].damage += damage;
}

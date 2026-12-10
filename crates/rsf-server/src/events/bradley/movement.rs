//! The Bradley's current path (`currentPath`, `currentPathIndex`, `pathLooping`) and its planning:
//! `UpdateMovement_Patrol` (a random interest node, A* over the patrol path) and
//! `UpdateMovement_Hunt` (the nodes near the target's last seen position).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::{Vec3 as PVec3, v3};

use super::path::{self, distance};
use super::{Bradley, time};
use crate::math::mathf;
use crate::math::unity::{FORWARD, normalized_v, rotate};

pub fn forward(b: &Bradley) -> PVec3 {
    rotate(b.rot, FORWARD)
}

pub fn right(b: &Bradley) -> PVec3 {
    rotate(b.rot, v3(1.0, 0.0, 0.0))
}

/// port: BradleyAPC.HasPath (a null `currentPath` is empty here)
#[crate::probe::hit(vector = super::vector::has_path)]
pub fn has_path(b: &Bradley) -> bool {
    !b.path.is_empty()
}

/// port: BradleyAPC.ClearPath
#[crate::probe::hit]
pub fn clear_path(b: &mut Bradley) {
    b.path.clear();
    b.index = -1;
}

/// port: BradleyAPC.GetCurrentPathDestination
#[crate::probe::hit]
pub fn current_path_destination(b: &Bradley) -> PVec3 {
    if has_path(b) { b.path[b.index as usize] } else { b.pos }
}

/// port: BradleyAPC.AtCurrentPathNode
#[crate::probe::hit]
fn at_current_path_node(b: &Bradley) -> bool {
    b.index >= 0 && (b.index as usize) < b.path.len() && distance(b.pos, b.path[b.index as usize]) <= stopping_dist()
}

/// port: BradleyAPC.PathComplete
#[crate::probe::hit]
pub fn path_complete(b: &Bradley) -> bool {
    !has_path(b) || (b.index == b.path.len() as i32 - 1 && at_current_path_node(b))
}

pub fn stopping_dist() -> f32 {
    2.0
}

/// port: BradleyAPC.GetLoopedIndex
#[crate::probe::hit]
fn looped_index(b: &Bradley, index: i32) -> i32 {
    let n = b.path.len() as i32;
    if n == 0 {
        return 0;
    }
    if !b.looping {
        return index.mono_clamp(0, n - 1);
    }
    if index >= n {
        return index % n;
    }
    if index < 0 {
        return n - (index % n).abs();
    }
    index
}

/// port: BradleyAPC.PathDirection
#[crate::probe::hit]
pub fn path_direction(b: &Bradley, index: i32) -> PVec3 {
    if b.path.len() <= 1 {
        return forward(b);
    }
    let index = looped_index(b, index);
    let (from, to) = if b.looping {
        (b.path[looped_index(b, index - 1) as usize], b.path[looped_index(b, index) as usize])
    } else {
        (if index >= 1 { b.path[index as usize - 1] } else { b.pos }, b.path[index as usize])
    };
    normalized_v(to - from)
}

/// port: BradleyAPC.ClosestPointAlongPath
#[crate::probe::hit]
fn closest_point_along_path(start: PVec3, end: PVec3, from: PVec3) -> PVec3 {
    let v = end - start;
    let t = mathf::clamp01(crate::math::unity::dot_v(v, from - start) / sqr(end - start));
    start + v * t
}

fn sqr(v: PVec3) -> f32 {
    let (x, y, z) = (f64::from(v.x), f64::from(v.y), f64::from(v.z));
    (x * x + y * y + z * z) as f32
}

/// port: BradleyAPC.IdealPathPosition
#[crate::probe::hit]
fn ideal_path_position(b: &Bradley) -> PVec3 {
    if !has_path(b) {
        return b.pos;
    }
    let prev = looped_index(b, b.index - 1);
    if prev == b.index {
        return b.path[b.index as usize];
    }
    closest_point_along_path(b.path[prev as usize], b.path[b.index as usize], b.pos)
}

/// port: BradleyAPC.Direction2D
#[crate::probe::hit]
pub fn direction_2d(at: PVec3, from: PVec3) -> PVec3 {
    normalized_v(v3(at.x, 0.0, at.z) - v3(from.x, 0.0, from.z))
}

/// port: BradleyAPC.AdvancePathMovement
#[crate::probe::hit]
pub fn advance_path_movement(b: &mut Bradley, force: bool) {
    if !has_path(b) {
        return;
    }
    if force || at_current_path_node(b) || b.index == -1 {
        b.index = looped_index(b, b.index + 1);
    }
    if path_complete(b) {
        return clear_path(b);
    }
    let mut ideal = ideal_path_position(b);
    let node = b.path[b.index as usize];
    let a = distance(ideal, node);
    let near = mathf::inverse_lerp_exact(8.0, 0.0, distance(b.pos, ideal));
    ideal = ideal + direction_2d(node, ideal) * mathf::min(a, near * 20.0);
    b.destination = ideal;
}

fn set_path(b: &mut Bradley, prefix: &[PVec3], nodes: impl IntoIterator<Item = PVec3>, final_destination: PVec3) {
    b.path.clear();
    b.path.extend_from_slice(prefix);
    b.path.extend(nodes);
    b.index = -1;
    b.looping = false;
    b.final_destination = final_destination;
}

/// port: BradleyAPC.UpdateMovement_Patrol
#[crate::probe::hit]
pub fn update_movement_patrol(world: &mut World, b: &mut Bradley) {
    let now = time(world);
    let Some(patrol) = b.patrol.clone() else { return };
    if now < b.next_patrol_time {
        return;
    }
    b.next_patrol_time = now + 20.0;
    if has_path(b) && !is_at_final_destination(b) {
        return;
    }
    let interest = patrol.random_interest_node_away_from(world, b.pos);
    let goal = patrol.closest_to_point(interest);
    let mut nodes = Vec::new();
    let engaged = path::engagement_path(&patrol, b.pos, forward(b), &mut nodes);
    let start = if engaged { nodes[nodes.len() - 1] } else { patrol.closest_to_point(b.pos) };
    let goal_pos = patrol.nodes[goal].pos;
    if distance(b.final_destination, goal_pos) <= 2.0 {
        return;
    }
    if goal == start {
        set_path(b, &[], [goal_pos], goal_pos);
    } else if let Some((found, _)) = path::find_path(&patrol, start, goal) {
        let prefix: Vec<PVec3> = if engaged { nodes[..nodes.len() - 1].iter().map(|&n| patrol.nodes[n].pos).collect() } else { Vec::new() };
        set_path(b, &prefix, found.into_iter().map(|n| patrol.nodes[n].pos), goal_pos);
    }
}

/// port: BradleyAPC.IsAtFinalDestination
#[crate::probe::hit]
fn is_at_final_destination(b: &Bradley) -> bool {
    let (dx, dz) = (f64::from(b.pos.x - b.final_destination.x), f64::from(b.pos.z - b.final_destination.z));
    ((dx * dx + dz * dz).sqrt() as f32) <= stopping_dist()
}

/// port: BradleyAPC.UpdateMovement_Hunt
#[crate::probe::hit]
pub fn update_movement_hunt(world: &mut World, b: &mut Bradley) {
    let Some(patrol) = b.patrol.clone() else { return };
    let Some(t) = b.targets.first().copied() else { return };
    if !super::targets::is_valid(world, &t) {
        return;
    }
    let now = time(world);
    let visible = super::targets::is_visible(&t, now);
    if has_path(b) && visible {
        if b.path.len() > 1 {
            let item = b.path[b.index as usize];
            clear_path(b);
            b.path.push(item);
            b.final_destination = item;
            b.index = 0;
        }
        return;
    }
    if now <= b.next_engagement_path_time || has_path(b) || visible {
        return;
    }
    let mut nodes = Vec::new();
    let engaged = path::engagement_path(&patrol, b.pos, forward(b), &mut nodes);
    let start = if engaged { nodes[nodes.len() - 1] } else { patrol.closest_to_point(b.pos) };
    let near = patrol.nodes_near(t.last_seen_position, 30.0);
    let eye_y = super::turret::eye_local_y(world);
    let mut best: Option<(Vec<usize>, usize)> = None;
    let mut cost = f32::INFINITY;
    for &n in &near {
        let p = patrol.nodes[n].pos + v3(0.0, eye_y, 0.0);
        if !crate::entity::guards::is_visible_from(world, t.entity, p, f32::INFINITY) {
            continue;
        }
        if let Some((found, c)) = path::find_path(&patrol, start, n).filter(|(_, c)| *c < cost) {
            best = Some((found, n));
            cost = c;
        }
    }
    if best.is_none() && !near.is_empty() {
        let n = near[crate::rand::range_int(world, "BradleyAPC.UpdateMovement_Hunt", 0, near.len() as i32) as usize];
        if let Some((found, c)) = path::find_path(&patrol, start, n)
            && c < cost
        {
            best = Some((found, n));
        }
    }
    if let Some((found, goal)) = best {
        let prefix: Vec<PVec3> = if engaged { nodes[..nodes.len() - 1].iter().map(|&n| patrol.nodes[n].pos).collect() } else { Vec::new() };
        set_path(b, &prefix, found.into_iter().map(|n| patrol.nodes[n].pos), patrol.nodes[goal].pos);
    }
    b.next_engagement_path_time = now + 5.0;
}

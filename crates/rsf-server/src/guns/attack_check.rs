//! `BasePlayer.OnProjectileAttack`'s ProjectileHack block (`projectile_protection` 6): network
//! range, bone, water, entity/player distance, speed/distance/desync, trajectory, angle and
//! velocity change, update count, line of sight. Every failure logs and marks the hit invalid.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::fired::{FORGIVENESS, FiredProjectile};
use crate::combat::skeleton::{area, skeleton_lookup};
use super::math::{GRAVITY, angle, normalize, simulate, trajectory_distance};
use super::update::{DESYNC, frame_slack, lifetime};
use super::verify::{log, short_name};
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::entity::attack::desync_clamped;
use crate::entity::bounds::{antihack_padding, antihack_velocity, distance};
use crate::entity::estimated;
use crate::entity::groups::Groups;
use crate::entity::player::{Player, flags};
use crate::entity::tick_history::magnitude;
use crate::melee::check::history_distance;
use crate::truth::StringPool;

/// `antihack.projectile_trajectory` / `_trajectory_update` / `_anglechange` /
/// `_velocitychange` / `_update_limit` / `tickhistoryforgiveness`.
const TRAJECTORY: f32 = 2.0;
const TRAJECTORY_UPDATE: f32 = 0.02;
const ANGLE_CHANGE: f32 = 60.0;
const VELOCITY_CHANGE: f32 = 1.1;
const UPDATE_LIMIT: usize = 4;
const TICK_HISTORY_FORGIVENESS: f32 = 0.1;

/// The client's report and the server's re-simulation of the flight up to it.
pub struct Report {
    /// `clamp(travelTime, fired.travelTime, 8)`.
    pub travel: f32,
    pub hit_velocity: PVec3,
    pub hit_distance: f32,
}

/// Where the server's simulation put the projectile at the hit.
pub struct Simulated {
    pub position: PVec3,
    pub velocity: PVec3,
    pub partial_time: f32,
}

/// `Projectile.WaterMaterialID()`.
pub fn is_water(world: &World, material: u32) -> bool {
    material != 0 && material == world.resource::<StringPool>().get("Water")
}

/// port: BasePlayer.OnProjectileAttack (the `protection > 0` block) — `(valid, simulated)`.
pub fn validate(
    world: &World,
    player: Entity,
    info: &HitInfo,
    p: &mut FiredProjectile,
    r: &Report,
) -> (bool, Simulated) {
    let def = p.ammo.projectile.clone();
    let name = def.name.clone();
    let mut sim = Simulated {
        position: p.position,
        velocity: p.velocity,
        partial_time: p.partial_time,
    };
    let target = info.hit_entity;
    let target_name = target.map_or_else(|| "world".to_owned(), |t| short_name(world, t));
    let hit_player = target.and_then(|t| world.get::<Player>(t).map(|pl| (t, pl)));
    let water = is_water(world, info.hit_material);
    let mut valid = true;
    let hi = 1.0 + FORGIVENESS;
    let (server, desync) = lifetime(world, p.fired_time, r.travel);
    p.desync_life_time = desync;
    let elapsed = server.min(r.travel);
    let (client, frames) = frame_slack(world);
    let player_desync = desync_clamped(world, Some(player)).unwrap_or(0.0);
    let max_time = (player_desync + elapsed + client + frames) * hi;
    let entity_dt = if p.protection >= 6 {
        (player_desync + client + frames) * hi
    } else {
        max_time
    };
    let travelled = magnitude(p.initial_position - info.hit_position_world);
    let mask = super::update::UPDATE_LOS_MASK | 0x1 | 0x100;
    if let Some(t) = target
        && !subscribed(world, player, t)
    {
        fail(&mut valid, "Entity out of network range".into());
    }
    // `hitEntity as BasePlayer`: NPCs too.
    let base_player = hit_player.map(|(t, _)| t).or(target.filter(|&t| crate::npc::is(world, t)));
    if let Some(t) = base_player
        && skeleton_lookup(world, t, info.hit_bone) == area::NONE
    {
        fail(
            &mut valid,
            format!(
                "Bone is invalid ({name} on {target_name} bone {})",
                info.hit_bone
            ),
        );
    }
    if water {
        if target.is_some() {
            fail(
                &mut valid,
                format!("Projectile water hit on entity ({name} on {target_name})"),
            );
        }
        // TODO water map: WaterLevel.Test is the ocean at rest only.
        if info.hit_position_world.y - 0.5 > 0.0 {
            fail(
                &mut valid,
                format!("Projectile water level ({name} on {target_name})"),
            );
        }
    }
    if p.protection >= 2 {
        let fresh_player = hit_player
            .filter(|(_, pl)| !pl.has(flags::SLEEPING) && !pl.has(super::verify::WOUNDED));
        if let (true, Some((t, _))) = (p.protection >= 6, fresh_player) {
            let allowed = antihack_padding(world, t) + TICK_HISTORY_FORGIVENESS;
            let d = history_distance(world, t, info.hit_position_world);
            p.entity_distance = d;
            if d > allowed {
                fail(
                    &mut valid,
                    format!(
                        "Player too far away ({name} on {target_name} with {d}m > {allowed}m in {entity_dt}s)"
                    ),
                );
            }
        } else if let Some(t) = target {
            let allowed = antihack_padding(world, t) + entity_dt * antihack_velocity(world, t);
            let d = distance(world, t, info.hit_position_world);
            p.entity_distance = d;
            if d > allowed {
                fail(
                    &mut valid,
                    format!(
                        "Entity too far away ({name} on {target_name} with {d}m > {allowed}m in {entity_dt}s)"
                    ),
                );
            }
        }
    }
    if p.protection >= 1 {
        let entity_move = target.map_or(0.0, |t| entity_dt * antihack_velocity(world, t));
        let fastest = def.initial_distance + max_time * magnitude(p.initial_velocity);
        let farthest = r.hit_distance
            + 1.0
            + magnitude(p.position_offset)
            + entity_move
            + magnitude(estimated::get(world, player).velocity);
        if travelled > fastest {
            fail(
                &mut valid,
                format!(
                    "Projectile too fast ({name} on {target_name} with {travelled}m > {fastest}m in {max_time}s)"
                ),
            );
        }
        if travelled > farthest {
            fail(
                &mut valid,
                format!(
                    "Projectile too far away ({name} on {target_name} with {travelled}m > {farthest}m in {max_time}s)"
                ),
            );
        }
        if desync > DESYNC {
            fail(
                &mut valid,
                format!("Projectile desync ({name} on {target_name} with {desync}s > {DESYNC}s)"),
            );
        }
    }
    if p.protection >= 4 {
        let gravity = GRAVITY * def.gravity_modifier;
        let prev = simulate(
            &mut sim.position,
            &mut sim.velocity,
            &mut sim.partial_time,
            r.travel - p.travel_time,
            gravity,
            def.drag,
        );
        let offset = magnitude(p.initial_position_offset);
        let start = (trajectory_distance(prev, sim.position, sim.velocity, info.point_start)
            - offset)
            .max(0.0);
        let end = (trajectory_distance(prev, sim.position, sim.velocity, info.hit_position_world)
            - offset)
            .max(0.0);
        p.start_point_mismatch = start;
        p.end_point_mismatch = end;
        if start > TRAJECTORY {
            fail(
                &mut valid,
                format!(
                    "Start position trajectory ({name} on {target_name} with {start}m > {TRAJECTORY}m)"
                ),
            );
        }
        if end > TRAJECTORY {
            fail(
                &mut valid,
                format!(
                    "End position trajectory ({name} on {target_name} with {end}m > {TRAJECTORY}m)"
                ),
            );
        }
        if p.trajectory_mismatch > TRAJECTORY_UPDATE {
            fail(
                &mut valid,
                format!(
                    "Update position trajectory ({name} on {target_name} with {}m > {TRAJECTORY_UPDATE}m)",
                    p.trajectory_mismatch
                ),
            );
        }
        if r.hit_velocity != PVec3::ZERO && sim.velocity != PVec3::ZERO {
            let turn = angle(r.hit_velocity, sim.velocity);
            let ratio = magnitude(r.hit_velocity) / magnitude(sim.velocity);
            if turn > ANGLE_CHANGE {
                fail(
                    &mut valid,
                    format!(
                        "Trajectory angle change ({name} on {target_name} with {turn}deg > {ANGLE_CHANGE}deg)"
                    ),
                );
            }
            if ratio > VELOCITY_CHANGE {
                fail(
                    &mut valid,
                    format!(
                        "Trajectory velocity change ({name} on {target_name} with {ratio} > {VELOCITY_CHANGE})"
                    ),
                );
            }
        }
    }
    if p.protection >= 3 {
        let n = p.simulated_positions.len();
        if n > UPDATE_LIMIT {
            fail(
                &mut valid,
                format!("projectile_update_limit exceeded on attack ({n} > {UPDATE_LIMIT})"),
            );
        }
        if valid {
            let mut hit = info.hit_position_world;
            if !water {
                hit = hit - normalize(sim.velocity) * 0.001;
            }
            let ray = super::los::position_on_ray(info, def.thickness, hit);
            let basic = super::los::basic(world, p, info.point_start, ray, hit, mask);
            let detailed = !basic || super::los::detailed(world, p, mask);
            if !(basic && detailed) {
                if target.is_some() {
                    let which = if basic {
                        "projectile_los_detailed"
                    } else {
                        "projectile_los"
                    };
                    fail(
                        &mut valid,
                        format!(
                            "Line of sight {which} ({name} on {target_name}) {:?} {:?} {ray:?} {hit:?}",
                            p.position, info.point_start
                        ),
                    );
                } else {
                    valid = false;
                }
            }
        }
        if let (true, Some((t, _))) = (valid, hit_player)
            && !super::los::player(world, info.hit_position_world, t, mask)
        {
            fail(
                &mut valid,
                format!("Line of sight player ({name} on {target_name})"),
            );
        }
    }
    (valid, sim)
}

fn fail(valid: &mut bool, why: String) {
    log("ProjectileHack", &why);
    *valid = false;
}

/// `net.subscriber.IsSubscribed(hitEntity.net.group)`.
fn subscribed(world: &World, player: Entity, target: Entity) -> bool {
    let (Some(conn), Some(g)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(target).and_then(|n| n.group),
    ) else {
        return true;
    };
    world.resource::<Groups>().subscribers(g).contains(&conn)
}

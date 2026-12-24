//! `BasePlayer.OnProjectileUpdate` / `OnProjectileRicochet`: the client's mid-flight reports on
//! a fired projectile, validated (`projectile_protection` 6) and folded into its record.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_net::{NetError, NetReader};
use rsf_physics::Vec3 as PVec3;
use rsf_physics::layers::mask;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{PlayerProjectileRicochet, PlayerProjectileUpdate};

use super::fired::{self, FORGIVENESS, expired};
use super::math::{
    GRAVITY, MOVE_DELTA, decrement, increment, normalize, simulate, trajectory_distance,
};
use super::verify::log;
use crate::entity::Networkable;
use crate::entity::attack::desync_clamped;
use crate::entity::colliders::owner;
use crate::entity::tick_history::magnitude;
use crate::physics::Physics;
use crate::sim::SimTime;

/// `antihack.projectile_*` (26139947 defaults).
pub const CLIENT_FRAMES: f32 = 2.0;
pub const SERVER_FRAMES: f32 = 2.0;
pub const DESYNC: f32 = 1.0;
pub const BACKTRACKING: f32 = 0.01;
/// `Time.fixedDeltaTime` (`physics.steps` 16).
pub const FIXED_DELTA: f32 = 0.0625;
/// `Layers.MeleeLineOfSightCheck` + Terrain (`projectile_terraincheck`) + Vehicle_Large
/// (`projectile_vehiclecheck`).
pub const UPDATE_LOS_MASK: i32 = mask::MELEE_LINE_OF_SIGHT_CHECK | mask::TERRAIN | 0x0800_0000;

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> PVec3 {
    rsf_physics::v3(p.x, p.y, p.z)
}

/// The `(serverLifetime, desync)` pair both reports compute: the projectile's server age
/// (ulp-padded, clamped to 8 s) and its gap to the client's `travelTime`.
pub fn lifetime(world: &World, fired_time: f32, travel: f32) -> (f32, f32) {
    let now = crate::sim::realtime(world);
    let server = (increment(now) - decrement(fired_time)).mono_clamp(0.0, fired::LIFETIME);
    (server, (server - travel).abs())
}

/// `projectile_clientframes / 60` + `projectile_serverframes × max(Δt, smoothΔt, fixedΔt)`.
pub fn frame_slack(world: &World) -> (f32, f32) {
    let dt = world.resource::<SimTime>().slack_delta().max(FIXED_DELTA);
    (CLIENT_FRAMES / 60.0, SERVER_FRAMES * dt)
}

/// port: BasePlayer.OnProjectileUpdate (guard `FromOwner`) — a decode failure kicks.
#[crate::probe::hit]
pub fn on_projectile_update(
    world: &mut World,
    player: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    let u: PlayerProjectileUpdate = NetReader::new(args).game_proto(Limits::rpc())?;
    let (cur, cur_vel) = (v(&u.cur_position), v(&u.cur_velocity));
    let id = u.projectile_id;
    if !cur.is_finite() || !cur_vel.is_finite() || !u.travel_time.is_finite() {
        log("ProjectileHack", &format!("Contains NaN ({id})"));
        return Ok(());
    }
    let Some(mut p) = fired::get(world, player, id) else {
        log("ProjectileHack", &format!("Missing ID ({id})"));
        return Ok(());
    };
    if expired(world, &p) {
        log("ProjectileHack", &format!("Lifetime is zero ({id})"));
        return Ok(());
    }
    if p.ricochets > 0 {
        log(
            "ProjectileHack",
            &format!("Projectile update is ricochet ({id})"),
        );
        return Ok(());
    }
    let def = p.ammo.projectile.clone();
    let name = def.name.clone();
    let (mut position, mut velocity) = (p.position, p.velocity);
    let mut mismatch = p.trajectory_mismatch;
    let mut partial = p.partial_time;
    let travel = u.travel_time.mono_clamp(p.travel_time, fired::LIFETIME);
    let gravity = GRAVITY * def.gravity_modifier;
    let mut reported_vel = cur_vel;
    if p.protection > 0 {
        let (lo, hi) = (1.0 - FORGIVENESS, 1.0 + FORGIVENESS);
        let (server, desync) = lifetime(world, p.fired_time, travel);
        p.desync_life_time = desync;
        let elapsed = server.min(travel);
        let (client, frames) = frame_slack(world);
        let player_desync = desync_clamped(world, Some(player)).unwrap_or(0.0);
        let max_time = (elapsed + player_desync + client + frames) * hi;
        let min_time = ((elapsed - player_desync - client - frames) * lo).max(0.0);
        if p.protection >= 1 {
            let allowed = def.initial_distance + max_time * magnitude(p.initial_velocity);
            let d = magnitude(p.initial_position - cur);
            if d > allowed {
                log(
                    "ProjectileHack",
                    &format!("Projectile distance ({name} with {d}m > {allowed}m in {max_time}s)"),
                );
                return Ok(());
            }
            if desync > DESYNC {
                log(
                    "ProjectileHack",
                    &format!("Projectile desync ({name} with {desync}s > {DESYNC}s)"),
                );
                return Ok(());
            }
            let (low, high) = speed_window(
                p.initial_velocity,
                if p.hits == 0 {
                    p.initial_velocity
                } else {
                    p.velocity
                },
                gravity,
                def.drag,
                min_time,
                max_time,
            );
            let speed = magnitude(cur_vel);
            if speed < low * lo {
                log(
                    "ProjectileHack",
                    &format!("Projectile velocity too low ({name} with {speed} < {low})"),
                );
                return Ok(());
            }
            if speed > high * hi {
                log(
                    "ProjectileHack",
                    &format!("Projectile velocity too high ({name} with {speed} > {high})"),
                );
                return Ok(());
            }
        }
        if p.protection >= 3 {
            let back = normalize(cur - p.position) * BACKTRACKING;
            let ignore = p
                .last_entity_hit
                .and_then(|e| world.get::<Networkable>(e))
                .map(|n| owner(n.id));
            let phys = world.resource::<Physics>();
            if !phys.game().line_of_sight(
                p.position - back,
                cur + back,
                UPDATE_LOS_MASK,
                0.0,
                0.0,
                ignore,
            ) {
                log(
                    "ProjectileHack",
                    &format!("Line of sight ({name} on update) {:?} {cur:?}", p.position),
                );
                return Ok(());
            }
        }
        if p.protection >= 4 {
            let prev = simulate(
                &mut position,
                &mut velocity,
                &mut partial,
                travel - p.travel_time,
                gravity,
                def.drag,
            );
            p.simulated_positions.push(position);
            let d = trajectory_distance(prev, position, velocity, cur);
            mismatch += (d - magnitude(p.position_offset)).max(0.0);
        }
        if p.protection >= 5 {
            if p.inherited_velocity != PVec3::ZERO {
                let expected = p.inherited_velocity + velocity;
                let s = magnitude(reported_vel);
                if s > 2.0 * magnitude(expected) || s < 0.5 * magnitude(expected) {
                    reported_vel = expected;
                }
                p.inherited_velocity = PVec3::ZERO;
            } else {
                reported_vel = velocity;
            }
        }
    }
    p.updates += 1;
    p.position = cur;
    p.velocity = reported_vel;
    p.travel_time = travel;
    p.partial_time = partial;
    p.trajectory_mismatch = mismatch;
    p.position_offset = PVec3::ZERO;
    fired::put(world, player, id, p);
    Ok(())
}

/// The slowest the (possibly hit) projectile and the fastest the fresh one may be between
/// `min_time` and `max_time` of flight, in 1/32 s steps (OnProjectileUpdate's velocity window).
fn speed_window(
    initial: PVec3,
    current: PVec3,
    gravity: PVec3,
    drag: f32,
    min_time: f32,
    max_time: f32,
) -> (f32, f32) {
    let (mut fast, mut slow) = (initial, current);
    let k = drag * MOVE_DELTA;
    let g = gravity * MOVE_DELTA;
    let first = crate::math::mathf::floor_to_int(min_time / MOVE_DELTA);
    let last = crate::math::mathf::ceil_to_int(max_time / MOVE_DELTA);
    let advance = |x: &mut PVec3| {
        *x = *x + g;
        *x = *x - *x * k;
    };
    for _ in 0..first {
        advance(&mut fast);
        advance(&mut slow);
    }
    let (mut high, mut low) = (magnitude(fast), magnitude(slow));
    for _ in first..last {
        advance(&mut fast);
        advance(&mut slow);
        low = low.min(magnitude(slow));
        high = high.max(magnitude(fast));
    }
    (low, high)
}

/// port: BasePlayer.OnProjectileRicochet (guard `FromOwner`) — counts the ricochet; updates
/// and attacks of a ricocheted projectile are refused afterwards.
#[crate::probe::hit]
pub fn on_projectile_ricochet(
    world: &mut World,
    player: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    let r: PlayerProjectileRicochet = NetReader::new(args).game_proto(Limits::rpc())?;
    let id = r.projectile_id;
    let vecs = [
        &r.hit_position,
        &r.in_velocity,
        &r.out_velocity,
        &r.hit_normal,
    ];
    if vecs.iter().any(|p| !v(p).is_finite()) || !r.travel_time.is_finite() {
        log("ProjectileHack", &format!("Contains NaN ({id})"));
        return Ok(());
    }
    let Some(mut p) = fired::get(world, player, id) else {
        log("ProjectileHack", &format!("Missing ID ({id})"));
        return Ok(());
    };
    if expired(world, &p) {
        log("ProjectileHack", &format!("Lifetime is zero ({id})"));
        return Ok(());
    }
    p.ricochets += 1;
    fired::put(world, player, id, p);
    Ok(())
}

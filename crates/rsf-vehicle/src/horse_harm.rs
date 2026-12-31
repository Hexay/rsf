//! What hurts a `RidableHorse` the PhysX scene simulates: its collisions, landings, drowning and too long a fall.
//! TODO(exact): float widths of the scalar expressions.

use rsf_unity::arr::{self, V3};
use rsf_unity::mathf::{clamp, clamp01, inverse_lerp, lerp};

use crate::Vehicle;
use crate::env::Env;
use crate::horse_body::horse_damage_from_falling;
use crate::horse_drive::Rig;

/// `Rust.DamageType`
pub const DROWNED: usize = 4;
const FALL: usize = 12;
const COLLISION: usize = 23;
/// The prefab's `minCollisionDamageForce`, `maxCollisionDamageForce`, `playerDamageThreshold`, `playerRagdollThreshold`,
/// `maxAirTimeBeforeRagdoll`; its `collisionDamageMultiplier` is 1.
const FORCES: (f32, f32) = (5000.0, 15000.0);
const RIDER_THRESHOLD: f32 = 30.0;
const RAGDOLL_THRESHOLD: f32 = 50.0;
const MOST_AIR_TIME: f32 = 2.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Harm {
    /// `Hurt(amount, type, this, useProtection: false)`; drowning names no attacker.
    Hurt(f32, usize),
    /// `DamageAllRiders(damage)`
    Riders(f32),
    /// `RagdollAllRiders(force)`
    ThrowRiders(V3),
    /// `RagdollHorse()`
    Ragdoll,
    /// `TryShowCollisionFX(transform.position)`
    Effect,
}

/// RidableHorse.ProcessCollision's damage for a touch of `relative_velocity` whose contact 0 has `normal`, kept as
/// `damageSinceLastTick` until the next tick; whether `TryShowCollisionFX` follows.
pub fn queue_collision(v: &mut Vehicle, relative_velocity: V3, normal: V3, forward: V3, mass: f32) -> bool {
    let head_on = clamp01(arr::dot(arr::scale(normal, -1.0), forward));
    let force = arr::magnitude(relative_velocity) * mass * lerp(0.2, 1.0, head_on);
    let num = inverse_lerp(FORCES.0, FORCES.1, force);
    if num <= 0.0 {
        return false;
    }
    let pending = &mut v.horse.run.collision;
    *pending = pending.max(lerp(1.0, 200.0, num));
    true
}

/// port: RidableHorse.DoCollisionDamage — false once the horse is dead.
pub fn do_collision_damage(env: &mut dyn Env, v: &mut Vehicle, rig: &Rig, damage: f32) -> bool {
    if damage > RIDER_THRESHOLD {
        env.horse_harm(v, Harm::Riders((damage - RIDER_THRESHOLD) / 4.0));
    }
    let throws = damage > RAGDOLL_THRESHOLD;
    if throws {
        // port: RidableHorse.GetMountRagdollVelocity — `lastCrashDamage` is `damage`
        env.horse_harm(v, Harm::ThrowRiders(arr::scale(arr::scale(rig.forward, clamp(damage, 0.0, 75.0)), 0.25)));
    }
    let alive = env.horse_harm(v, Harm::Hurt(damage, COLLISION));
    if alive && throws {
        env.horse_harm(v, Harm::Ragdoll);
    }
    alive
}

/// port: RidableHorse.OnLanded — false once the horse is dead.
pub fn on_landed(env: &mut dyn Env, v: &mut Vehicle) -> bool {
    let num = horse_damage_from_falling(v.horse.run.last_y_velocity.abs(), true, v.horse.run.air_time);
    if num == 0.0 {
        return true;
    }
    let alive = env.horse_harm(v, Harm::Hurt(num, FALL));
    env.horse_harm(v, Harm::Effect);
    if num > RIDER_THRESHOLD {
        env.horse_harm(v, Harm::Riders((num - RIDER_THRESHOLD) / 4.0));
    }
    if num > 100.0 {
        env.horse_harm(v, Harm::ThrowRiders([0.0; 3]));
    }
    alive
}

/// `airTime > maxAirTimeBeforeRagdoll`
pub fn fell_too_long(env: &mut dyn Env, v: &mut Vehicle) {
    if v.horse.run.air_time > MOST_AIR_TIME {
        env.horse_harm(v, Harm::ThrowRiders([0.0; 3]));
        env.horse_harm(v, Harm::Ragdoll);
    }
}

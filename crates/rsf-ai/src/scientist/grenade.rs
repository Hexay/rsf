//! `State_ThrowGrenade` with `Trans_CanThrowGrenade`: a lob just past where the target was last known, if nothing near
//! the thrower is in its way.

use super::target::{Payload, TargetEnv};
use crate::fsm::Status;
use crate::math::{self, V3};
use rsf_unity::arr;
use rsf_unity::mathf::ceil_to_int;
use rsf_unity::unity::angle_axis;

/// `thrownGrenadeKey`.
pub const THROWN_RECENTLY: &str = "ThrownGrenadeRecently";
const GRENADE_RADIUS: f32 = 0.2;
const EXPLOSION_RADIUS: f32 = 6.0;
const DURATION: f32 = 1.0;
const OVERSHOOT: f32 = 0.01;
const SEGMENTS: f32 = 5.0;
const GRAVITY: f32 = -9.81;
const UP: V3 = [0.0, 1.0, 0.0];

#[derive(Debug, Clone, Default)]
pub struct Grenade {
    /// `deployedGrenadePrefab`; empty = none.
    pub prefab: String,
    pub cooldown: f32,
    pub remaining: f32,
}

/// port: Rust.Ai.Gen2.Trans_CanThrowGrenade.EvaluateAtInterval
pub fn can_throw(env: &mut impl TargetEnv, payload: &mut Payload) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_CanThrowGrenade.EvaluateAtInterval");
    let Some(lkp) = env.target_lkp(false, false, true) else { return false };
    let eye = env.eye_position();
    let Some((landing, velocity)) = landing_point(eye, lkp) else { return false };
    if !lands(eye, landing, velocity, |from, dir, len| env.trace_grenade(from, dir, GRENADE_RADIUS, len)) {
        return false;
    }
    payload.velocity = Some(velocity);
    true
}

/// port: Rust.Ai.Gen2.State_ThrowGrenade.FindPotentialLandingPoint
/// The place 1 m past `lkp` and the velocity that gets there.
pub fn landing_point(eye: V3, lkp: V3) -> Option<(V3, V3)> {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ThrowGrenade.FindPotentialLandingPoint");
    let to = math::normalize_xz_2d(math::sub(lkp, eye));
    let landing = math::add(lkp, math::scale(to, 1.0));
    let side = math::normalized(math::cross(UP, to));
    [10.0, 20.0].into_iter().find_map(|lift| {
        let aim = math::add(to, math::rotate(arr::arr4(angle_axis(lift, arr::vec3(side))), UP));
        let speed = throw_velocity(eye, landing, aim);
        (!speed.is_nan()).then(|| (landing, math::scale(aim, speed)))
    })
}

/// port: ThrownWeapon.GetThrowVelocity
pub fn throw_velocity(from: V3, to: V3, aim: V3) -> f32 {
    rsf_vectors::cover::hit("ThrownWeapon.GetThrowVelocity");
    let d = math::sub(to, from);
    let [flat, rise, aim_flat, aim_rise] = [math::magnitude([d[0], 0.0, d[2]]), d[1], math::magnitude([aim[0], 0.0, aim[2]]), aim[1]].map(f64::from);
    let sq = 0.5 * f64::from(GRAVITY) * flat * flat / (aim_flat * (aim_flat * rise - aim_rise * flat));
    f64::from(sq as f32).sqrt() as f32
}

/// port: Rust.Ai.Gen2.State_ThrowGrenade.ValidateLandingPoint
/// The first thing hit on the way is over 6 m from the thrower and within 6 m of `to`. `trace(from, direction, length)`.
pub fn lands(from: V3, to: V3, velocity: V3, mut trace: impl FnMut(V3, V3, f32) -> Option<V3>) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ThrowGrenade.ValidateLandingPoint");
    let flat = |v: V3| math::magnitude([v[0], 0.0, v[2]]);
    let speed = flat(velocity);
    if speed < 0.001 {
        return false;
    }
    let time = (f64::from(flat(math::sub(to, from))) / f64::from(speed) + f64::from(OVERSHOOT)) as f32;
    let count = ceil_to_int(time / (time / SEGMENTS));
    let step = time / count as f32;
    let gravity = [0.0, GRAVITY, 0.0];
    let (mut at, mut v, mut elapsed) = (from, velocity, 0.0_f32);
    for _ in 0..count {
        if elapsed >= time {
            break;
        }
        let dt = step.min(time - elapsed);
        let fall = math::scale(math::scale(math::scale(gravity, 0.5), dt), dt);
        let next = math::add(math::add(at, math::scale(v, dt)), fall);
        let leg = math::sub(next, at);
        let len = math::magnitude(leg);
        if len > 0.001
            && let Some(hit) = trace(at, math::normalized(leg), len)
        {
            return math::distance(hit, from) > EXPLOSION_RADIUS && math::distance(hit, to) <= EXPLOSION_RADIUS;
        }
        at = next;
        v = math::add(v, math::scale(gravity, dt));
        elapsed += dt;
    }
    false
}

impl Grenade {
    /// port: Rust.Ai.Gen2.State_ThrowGrenade.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TargetEnv, payload: &Payload) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ThrowGrenade.OnStateEnter");
        let Some(velocity) = payload.velocity else { return Status::FAILURE };
        let eye = env.eye_position();
        if !env.spawn_grenade(&self.prefab, eye, velocity) {
            return Status::FAILURE;
        }
        self.remaining = DURATION;
        env.allow_shooting(false);
        env.note_grenade(None, self.cooldown);
        for ally in env.perceived_allies() {
            env.note_grenade(Some(ally.id), self.cooldown);
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_ThrowGrenade.OnStateUpdate
    pub fn update(&mut self, dt: f32) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ThrowGrenade.OnStateUpdate");
        self.remaining -= dt;
        if self.remaining <= 0.0 { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.State_ThrowGrenade.OnStateExit
    pub fn exit(env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ThrowGrenade.OnStateExit");
        env.allow_shooting(true);
    }
}

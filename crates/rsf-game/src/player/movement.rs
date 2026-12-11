//! Local movement prediction (Unity world space): walk/sprint/crouch at AntiHack's speeds, jump
//! and gravity, collide-and-slide, ground snapping. Pure: a body, an intent, a world, a step.
//! The client's PlayerWalkMovement is IL2CPP (absent from the server decompile), so speeds are
//! AntiHack's (`BasePlayer` 2.8 / 5.5 / 1.7) and gravity/jump are chosen to stay well inside
//! the flyhack budget (`JUMP_HEIGHT` 1.5 + forgiveness).

use super::collide::{
    MIN_GROUND_NORMAL_Y, STEP, has_headroom, noclip_clear, probe_ground, rise_limit,
    slide_horizontal, terrain_floor,
};
use rsf_client::movement::model_flags;
use rsf_physics::{PhysicsWorld, Vec3, v3};

pub const WALK_SPEED: f32 = 2.8;
pub const SPRINT_SPEED: f32 = 5.5;
pub const DUCK_SPEED: f32 = 1.7;
/// Unity's -9.81 times the player body's gravity multiplier 2.5 [recalled from the pre-IL2CPP
/// client; unverified].
pub const GRAVITY: f32 = 24.525;
/// Take-off speed for a 1.2 m apex.
pub const JUMP_SPEED: f32 = 7.67;
/// `BasePlayer.GetHeight`: standing / ducked.
pub const HEIGHT: f32 = 1.8;
pub const HEIGHT_DUCKED: f32 = 1.1;
const GROUND_ACCEL: f32 = 40.0;
const AIR_ACCEL: f32 = 4.0;
const DUCK_RATE: f32 = 5.0;
/// Ground within this far below the feet keeps a grounded player grounded (down slopes/steps).
const SNAP_DOWN: f32 = 0.5;
const MAX_FALL_SPEED: f32 = 60.0;
/// Larger frame steps are split so a hitch can't tunnel through thin geometry.
pub const MAX_SUBSTEP: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Feet, Unity world space.
    pub feet: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    /// 0 standing .. 1 crouched (`ModelState.ducking`).
    pub ducking: f32,
    /// The last step left the ground by jumping (`ModelState.Flag.Jumped` until landing).
    pub jumped: bool,
}

impl Body {
    pub fn at(feet: Vec3) -> Self {
        Self {
            feet,
            velocity: Vec3::ZERO,
            grounded: true,
            ducking: 0.0,
            jumped: false,
        }
    }

    pub fn height(&self) -> f32 {
        HEIGHT + (HEIGHT_DUCKED - HEIGHT) * self.ducking
    }

    /// `ModelState.flags` for this state.
    pub fn model_flags(&self, sprinting: bool) -> i32 {
        let mut f = 0;
        if self.grounded {
            f |= model_flags::ON_GROUND;
        }
        if self.ducking > 0.5 {
            f |= model_flags::DUCKED;
        }
        if self.jumped {
            f |= model_flags::JUMPED;
        }
        if sprinting {
            f |= model_flags::SPRINTING;
        }
        f
    }
}

/// One frame of player intent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intent {
    /// Local move axes: x right, z forward; each in -1..1.
    pub axes: [f32; 2],
    /// View yaw in Unity degrees (0 = +Z, 90 = +X).
    pub yaw: f32,
    pub sprint: bool,
    pub crouch: bool,
    pub jump: bool,
}

impl Intent {
    /// Sprinting needs forward input and standing, as vanilla's.
    pub fn sprinting(&self, body: &Body) -> bool {
        self.sprint && self.axes[1] > 0.0 && body.ducking < 0.5
    }

    fn wish_velocity(&self, body: &Body) -> Vec3 {
        let (s, c) = self.yaw.to_radians().sin_cos();
        let (forward, right) = (v3(s, 0.0, c), v3(c, 0.0, -s));
        let dir = (forward * self.axes[1] + right * self.axes[0]).normalize_or_zero();
        let speed = if body.ducking > 0.5 {
            DUCK_SPEED
        } else if self.sprinting(body) {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };
        dir * speed
    }
}

fn approach(from: Vec3, to: Vec3, max: f32) -> Vec3 {
    let d = to - from;
    let len = d.length();
    if len <= max {
        to
    } else {
        from + d * (max / len)
    }
}

/// Advances `body` by `dt` seconds, split into substeps of at most [`MAX_SUBSTEP`].
pub fn advance_body(world: &PhysicsWorld, body: &mut Body, intent: &Intent, dt: f32) {
    let n = (dt / MAX_SUBSTEP).ceil().max(1.0);
    let mut intent = *intent;
    for _ in 0..n as u32 { // as-ok: substep count
        step(world, body, &intent, dt / n);
        intent.jump = false;
    }
}

fn step(world: &PhysicsWorld, body: &mut Body, intent: &Intent, dt: f32) {
    let duck_target = if intent.crouch { 1.0 } else { 0.0 };
    let next_duck =
        body.ducking + (duck_target - body.ducking).clamp(-DUCK_RATE * dt, DUCK_RATE * dt);
    let next_height = HEIGHT + (HEIGHT_DUCKED - HEIGHT) * next_duck;
    if next_duck >= body.ducking || has_headroom(world, body.feet, next_height) {
        body.ducking = next_duck;
    }

    let wish = intent.wish_velocity(body);
    let flat = v3(body.velocity.x, 0.0, body.velocity.z);
    let accel = if body.grounded {
        GROUND_ACCEL
    } else {
        AIR_ACCEL
    };
    let flat = approach(flat, wish, accel * dt);
    body.velocity = v3(flat.x, body.velocity.y, flat.z);

    let height = body.height();
    let before = body.feet;
    body.feet = slide_horizontal(world, body.feet, flat * dt, height);
    if dt > 0.0 {
        let slid = (body.feet - before) * (1.0 / dt);
        body.velocity = v3(slid.x, body.velocity.y, slid.z);
    }

    // Steep spots flicker out of `grounded` (unwalkable normal); any ground just below counts.
    let footing = body.grounded || probe_ground(world, body.feet, 0.05, 0.15).is_some();
    if footing && intent.jump && body.ducking < 0.5 {
        body.grounded = false;
        body.jumped = true;
        body.velocity.y = JUMP_SPEED;
    }
    if body.grounded {
        snap_to_ground(world, body);
    } else {
        fall(world, body, dt);
    }
    if let Some(floor) = terrain_floor(world, body.feet, 2.0) {
        body.feet.y = floor;
        if body.velocity.y < 0.0 {
            land(body);
        }
    }
    if !noclip_clear(world, body.feet) && noclip_clear(world, before) {
        // Keep the horizontal move at the old height when that is clear (falls next step).
        let level = v3(body.feet.x, before.y.max(body.feet.y), body.feet.z);
        if noclip_clear(world, level) {
            body.feet = level;
            body.grounded = false;
        } else {
            body.feet = before;
            body.velocity = Vec3::ZERO;
        }
    }
}

/// Grounded: follow the ground down (up to [`SNAP_DOWN`]) and up steps (up to [`STEP`]).
fn snap_to_ground(world: &PhysicsWorld, body: &mut Body) {
    match probe_ground(world, body.feet, STEP, SNAP_DOWN) {
        Some((y, n)) if n.y >= MIN_GROUND_NORMAL_Y => {
            body.feet.y = y;
            body.velocity.y = 0.0;
        }
        _ => {
            body.grounded = false;
            body.velocity.y = body.velocity.y.min(0.0);
        }
    }
}

fn fall(world: &PhysicsWorld, body: &mut Body, dt: f32) {
    body.velocity.y = (body.velocity.y - GRAVITY * dt).max(-MAX_FALL_SPEED);
    let dy = body.velocity.y * dt;
    if dy > 0.0 {
        let rise = rise_limit(world, body.feet, body.height(), dy);
        body.feet.y += rise;
        if rise < dy {
            body.velocity.y = 0.0;
        }
        return;
    }
    match probe_ground(world, body.feet, 0.05, -dy) {
        Some((y, n)) if n.y >= MIN_GROUND_NORMAL_Y => {
            body.feet.y = y;
            land(body);
        }
        _ => body.feet.y += dy,
    }
}

fn land(body: &mut Body) {
    body.grounded = true;
    body.jumped = false;
    body.velocity.y = 0.0;
}

#[cfg(test)]
#[path = "movement_tests.rs"]
mod tests;

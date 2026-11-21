//! `State_Circle` (orbit the target 5° per tick at `radius`) and `State_CircleDynamic` (chase
//! with a deviation angle and speed bursts on invoke timers).

use super::{SPRINT, StateEnv};
use crate::agent::Gait;
use crate::agent::rotation::look_rotation_native;
use crate::fsm::Status;
use crate::math::{self, V3};
use rsf_unity::mathf::{inverse_lerp, lerp};

fn w(x: f32) -> f64 {
    f64::from(x)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Circle {
    pub radius: f32,
    pub speed: Gait,
    pub clock_wise: bool,
    pub radius_offset: f32,
}

impl Default for Circle {
    fn default() -> Self {
        Self { radius: 16.0, speed: SPRINT, clock_wise: true, radius_offset: 0.0 }
    }
}

impl Circle {
    /// port: Rust.Ai.Gen2.State_Circle.OnStateEnter
    pub fn enter(&mut self, e: &mut impl StateEnv, payload_entity: Option<u64>) -> Status {
        if let Some(p) = payload_entity {
            e.try_set_target(p);
        }
        self.radius_offset = e.range("Rust.Ai.Gen2.State_Circle.OnStateEnter", -1.0, 1.0);
        self.clock_wise = e.value("Rust.Ai.Gen2.State_Circle.OnStateEnter") > 0.5;
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_Circle.OnStateExit
    pub fn exit(&mut self, e: &mut impl StateEnv) {
        e.agent_reset_path();
    }

    /// port: Rust.Ai.Gen2.State_Circle.GetCircleOrigin
    pub fn get_circle_origin(&self, e: &mut impl StateEnv) -> Option<V3> {
        e.find_target_position()
    }

    /// port: Rust.Ai.Gen2.State_Circle.OnStateUpdate
    pub fn update(&mut self, e: &mut impl StateEnv) -> Status {
        let Some(origin) = self.get_circle_origin(e) else { return Status::FAILURE };
        let r = self.radius + self.radius_offset;
        let me = e.owner_position();
        let yaw = rsf_unity::unity::euler_angles(rsf_unity::arr::quat4(look_rotation_native(math::sub(me, origin)))).y;
        let dir = if self.clock_wise { 1.0 } else { -1.0 };
        // TODO(exact): Mono may keep (yaw + 5*dir) * (PI/180) wide; narrowed at the local here.
        let f = ((w(yaw) + 5.0 * dir) * w(std::f32::consts::PI / 180.0)) as f32;
        let (s, c) = (w(f).sin() as f32, w(f).cos() as f32);
        let mut p = math::add(origin, [s * r, 0.0, c * r]);
        p[1] = lerp(origin[1], me[1], inverse_lerp(0.0, math::distance(origin, me), r));
        if e.agent_raycast(p) || !e.agent_set_destination(p, false, Some(self.speed), None) {
            return Status::FAILURE;
        }
        Status::NONE
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CircleDynamic {
    pub min_speed: Gait,
    pub max_speed: Gait,
    pub distance_speed_range: [f32; 2],
    pub angle_range: [f32; 2],
    pub angle_duration_range: [f32; 2],
    pub burst_duration_range: [f32; 2],
    pub burst_cooldown_range: [f32; 2],
    pub clock_wise: bool,
    pub burst_speed_index_offset: i32,
    pub random_angle: f32,
}

impl Default for CircleDynamic {
    fn default() -> Self {
        Self {
            min_speed: 0,
            max_speed: SPRINT,
            distance_speed_range: [10.0, 50.0],
            angle_range: [20.0, 80.0],
            angle_duration_range: [1.0, 3.0],
            burst_duration_range: [1.0, 3.0],
            burst_cooldown_range: [1.0, 10.0],
            clock_wise: true,
            burst_speed_index_offset: 0,
            random_angle: 0.0,
        }
    }
}

/// port: Rust.Ai.Gen2.State_CircleDynamic.UpdateBurstAction
pub const UPDATE_BURST: &str = "UpdateBurst";
/// port: Rust.Ai.Gen2.State_CircleDynamic.EndBurstAction
pub const END_BURST: &str = "EndBurst";
/// port: Rust.Ai.Gen2.State_CircleDynamic.UpdateAngleAction
pub const UPDATE_ANGLE: &str = "UpdateAngle";

impl CircleDynamic {
    /// port: Rust.Ai.Gen2.State_CircleDynamic.OnStateEnter
    pub fn enter(&mut self, e: &mut impl StateEnv, payload_entity: Option<u64>) -> Status {
        if let Some(p) = payload_entity {
            e.try_set_target(p);
        }
        self.clock_wise = e.value("Rust.Ai.Gen2.State_CircleDynamic.OnStateEnter") > 0.5;
        self.end_burst(e);
        self.update_angle(e);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_CircleDynamic.OnStateExit
    pub fn exit(&mut self, e: &mut impl StateEnv) {
        e.agent_reset_path();
        e.cancel_invoke(UPDATE_BURST);
        e.cancel_invoke(END_BURST);
        e.cancel_invoke(UPDATE_ANGLE);
    }

    /// port: Rust.Ai.Gen2.State_CircleDynamic.UpdateAngle
    pub fn update_angle(&mut self, e: &mut impl StateEnv) {
        let a = e.range("Rust.Ai.Gen2.State_CircleDynamic.UpdateAngle", self.angle_range[0], self.angle_range[1]);
        self.random_angle = a * if self.clock_wise { 1.0 } else { -1.0 };
        let d = e.range("Rust.Ai.Gen2.State_CircleDynamic.UpdateAngle", self.angle_duration_range[0], self.angle_duration_range[1]);
        e.invoke(UPDATE_ANGLE, d);
    }

    /// port: Rust.Ai.Gen2.State_CircleDynamic.UpdateBurst
    pub fn update_burst(&mut self, e: &mut impl StateEnv) {
        self.burst_speed_index_offset = 2;
        self.clock_wise = e.value("Rust.Ai.Gen2.State_CircleDynamic.UpdateBurst") > 0.5;
        let t = e.range("Rust.Ai.Gen2.State_CircleDynamic.UpdateBurst", self.burst_duration_range[0], self.burst_duration_range[1]);
        e.invoke(END_BURST, t);
    }

    /// port: Rust.Ai.Gen2.State_CircleDynamic.EndBurst
    pub fn end_burst(&mut self, e: &mut impl StateEnv) {
        self.burst_speed_index_offset = 0;
        let t = e.range("Rust.Ai.Gen2.State_CircleDynamic.EndBurst", self.burst_cooldown_range[0], self.burst_cooldown_range[1]);
        e.invoke(UPDATE_BURST, t);
    }

    /// port: Rust.Ai.Gen2.State_CircleDynamic.OnStateUpdate
    pub fn update(&mut self, e: &mut impl StateEnv) -> Status {
        self.update_with(e, |s, e, _, d, n| s.set_speed(e, d, n))
    }

    /// `OnStateUpdate` with a subclass's `SetSpeed(target, dist, normalizedDist)` override.
    pub fn update_with<E: StateEnv>(&mut self, e: &mut E, set_speed: impl FnOnce(&Self, &mut E, u64, f32, f32)) -> Status {
        let Some(t) = e.find_target() else { return Status::FAILURE };
        let p = e.position(t);
        let d = math::distance(e.owner_position(), p);
        let [lo, hi] = self.distance_speed_range;
        set_speed(self, e, t, d, inverse_lerp(lo, hi, d));
        let dev = math::remap_clamped(d, lo, hi, self.random_angle, 0.0);
        if !e.agent_set_destination(p, true, None, Some(dev)) {
            return Status::FAILURE;
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_CircleDynamic.SetSpeed
    pub fn set_speed(&self, e: &mut impl StateEnv, _dist: f32, normalized: f32) {
        e.agent_set_speed_ratio(normalized, self.min_speed, self.max_speed, self.burst_speed_index_offset);
    }
}

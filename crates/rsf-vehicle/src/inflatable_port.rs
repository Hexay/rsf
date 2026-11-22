//! `WaterInflatable` (WaterInflatable.cs; split from boat_port for size). Breadth pass: unwired.
//! Float expressions evaluate in double and round at the store (Mono).

use rsf_unity::arr::{clamp_magnitude, distance, magnitude};

use crate::boat_port::ON;
use crate::math::V3;

/// `WaterInflatable`'s fixed-update state and tuning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inflatable {
    pub max_speed: f32,
    pub head_space_check_radius: f32,
    pub has_head_space_check: bool,
    pub prev_sleeping: bool,
    pub force_clipping_check: bool,
    pub last_clip_check_position: V3,
}

impl Default for Inflatable {
    fn default() -> Self {
        Self { max_speed: 3.0, head_space_check_radius: 0.4, has_head_space_check: false, prev_sleeping: false, force_clipping_check: false, last_clip_check_position: [0.0; 3] }
    }
}

pub trait InflatableEnv {
    /// `base.VehicleFixedUpdate()` (BaseVehicle's).
    fn base_vehicle_fixed_update(&mut self, ent: u64);
    fn body_is_sleeping(&mut self, ent: u64) -> bool;
    /// `buoyancy.Wake()` when there is a buoyancy.
    fn buoyancy_wake(&mut self, ent: u64);
    fn linear_velocity(&mut self, ent: u64) -> V3;
    fn set_linear_velocity(&mut self, ent: u64, v: V3);
    fn any_mounted(&mut self, ent: u64) -> bool;
    fn position(&mut self, ent: u64) -> V3;
    fn set_position(&mut self, ent: u64, pos: V3);
    /// `GamePhysics.CheckSphere(headSpaceCheckPosition.position, r, 1218511105, Ignore)`
    fn head_space_blocked(&mut self, ent: u64, radius: f32) -> bool;
    /// `GetDismountPosition(GetMounted(), out _)`
    fn has_dismount_position(&mut self, ent: u64) -> bool;
    fn dismount_all_players(&mut self, ent: u64);
}

/// port: WaterInflatable.VehicleFixedUpdate
pub fn inflatable_vehicle_fixed_update(env: &mut dyn InflatableEnv, ent: u64, w: &mut Inflatable) {
    env.base_vehicle_fixed_update(ent);
    let flag = env.body_is_sleeping(ent);
    if w.prev_sleeping && !flag {
        env.buoyancy_wake(ent);
    }
    w.prev_sleeping = flag;
    if magnitude(env.linear_velocity(ent)) > w.max_speed {
        let v = clamp_magnitude(env.linear_velocity(ent), w.max_speed);
        env.set_linear_velocity(ent, v);
    }
    if !env.any_mounted(ent) || !w.has_head_space_check {
        return;
    }
    let position = env.position(ent);
    let half = w.head_space_check_radius as f64 * 0.5;
    let beyond = (distance(position, w.last_clip_check_position) as f64).partial_cmp(&half) == Some(std::cmp::Ordering::Greater);
    if !w.force_clipping_check && !beyond {
        return;
    }
    w.force_clipping_check = false;
    if env.head_space_blocked(ent, w.head_space_check_radius) {
        if !env.has_dismount_position(ent) {
            env.set_position(ent, w.last_clip_check_position);
        }
        env.dismount_all_players(ent);
    }
    w.last_clip_check_position = position;
}

/// port: WaterInflatable.LowPriorityCheck — `buoyancy.LowPriorityCheck(AnyMounted())`.
pub fn inflatable_low_priority_check(any_mounted: bool, buoyancy_low_priority_check: &mut dyn FnMut(bool)) {
    buoyancy_low_priority_check(any_mounted);
}

/// A `BaseVehicle` the inflatable touched: `(HasDriver(), IsMoving(), flags)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toucher {
    pub has_driver: bool,
    pub is_moving: bool,
    pub flags: i32,
}

fn gibs(t: &Toucher) -> bool {
    t.has_driver || t.is_moving || t.flags & ON != 0
}

/// port: WaterInflatable.OnCollision — `true`: `Kill(DestroyMode.Gib)`. `None`: not a vehicle.
pub fn inflatable_on_collision(hit_vehicle: Option<Toucher>) -> bool {
    hit_vehicle.is_some_and(|t| gibs(&t))
}

/// port: WaterInflatable.OnObjects — `true`: `Kill(DestroyMode.Gib)` (once). `None`: not a vehicle.
pub fn inflatable_on_objects(contents: &[Option<Toucher>]) -> bool {
    contents.iter().flatten().any(gibs)
}

/// port: WaterInflatable.OnEmpty — empty.
pub fn inflatable_on_empty() {}

/// `InvokeRandomized(LowPriorityCheck, 0, 5, 2.5)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvokeRandomized {
    pub delay: f32,
    pub repeat: f32,
    pub random: f32,
}

/// port: WaterInflatable.ServerInit — after `base.ServerInit()` (`base_server_init`): the centre of
/// mass from `centerOfMass.localPosition` (`set_center_of_mass`), `prevSleeping = false`, and the
/// low-priority check's schedule.
pub fn inflatable_server_init(w: &mut Inflatable, base_server_init: &mut dyn FnMut(), set_center_of_mass: &mut dyn FnMut()) -> InvokeRandomized {
    base_server_init();
    set_center_of_mass();
    w.prev_sleeping = false;
    InvokeRandomized { delay: 0.0, repeat: 5.0, random: 2.5 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflatable_gibs_on_driven_vehicle() {
        let t = Toucher { has_driver: false, is_moving: false, flags: ON };
        assert!(inflatable_on_collision(Some(t)));
        assert!(!inflatable_on_objects(&[None, Some(Toucher { flags: 0, ..t })]));
    }
}

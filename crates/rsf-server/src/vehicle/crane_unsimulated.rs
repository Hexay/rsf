//! A MagnetCrane's Rigidbody for its tick, with a PhysX actor or without; and `carPhysics.FixedUpdate` for one without
//! (physx off, or a body the scene doesn't hold): no wheels, so only the clock, the sleep and the tank throttles run.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_unity::arr::V3;
use rsf_vehicle::Vehicle;
use rsf_vehicle::car_physics::{CarPhysicsEnv, WheelHit};
use rsf_vehicle::crane_port::{Crane, UnsimulatedBody};
use rsf_vehicle::engine::{EngineState, state};
use rsf_vehicle::terrain::Surface;

use super::engine::env::WorldEnv;
use super::track::Track;

/// `rigidBody.linearVelocity`: its actor's, else the tracked one.
pub fn velocity(world: &World, e: Entity) -> Vec3 {
    #[cfg(feature = "physx")]
    if let Some(v) = super::car_px::velocity(world, e) {
        return v;
    }
    super::base_vehicle::local_velocity_server(world, e)
}

/// `rigidBody.IsSleeping()`: its actor's, else the unsimulated body's.
pub fn asleep(world: &World, e: Entity, c: &Crane) -> Option<bool> {
    #[cfg(feature = "physx")]
    if let Some(st) = crate::item_physics::physx::cars::state(world, e) {
        return Some(st.sleeping == 1);
    }
    let _ = (world, e);
    c.body.asleep
}

/// `GetSpeed()` then `carPhysics.FixedUpdate(fixedDeltaTime, speed)`.
pub fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    let e = env.e;
    let Some(f) = super::prefab(env.world, e).and_then(|p| p.fields.vehicle.as_ref()?.car.clone()) else { return };
    let speed = rsf_vehicle::env::get_speed(env, "GroundVehicle.GetSpeed", v.id);
    let mut cenv = CraneEnv {
        now: crate::determinism::start::time(env.world),
        has_driver: rsf_vehicle::env::has_driver(env, v.id),
        is_on: state(v) == EngineState::On,
        crane: v.crane,
        velocity: velocity(env.world, e),
        body: v.crane.body,
        slept: false,
    };
    let now = crate::sim::realtime(env.world);
    let mut st = v.car.physics.take().unwrap_or_else(|| rsf_vehicle::car_physics_update::new(&mut cenv, 0, 0.0, now));
    rsf_vehicle::car_physics_update::fixed_update(&mut cenv, &mut st, &f.settings, &[], crate::item_physics::FIXED_DT, speed);
    v.car.physics = Some(st);
    let slept = cenv.slept && cenv.body.asleep.is_some();
    v.crane.body = cenv.body;
    // PhysX's putToSleep zeroes both velocities
    if slept {
        v.crane.body.angular_velocity = [0.0; 3];
        if let Some(mut t) = env.world.get_mut::<Track>(e) {
            t.3 = Some(Vec3::ZERO);
        }
    }
}

struct CraneEnv {
    now: f32,
    has_driver: bool,
    is_on: bool,
    crane: Crane,
    velocity: Vec3,
    body: UnsimulatedBody,
    slept: bool,
}

const NO_WHEEL: &str = "a crane without an actor has no wheels";

/// Without wheels nothing reads the forces, the drag or the frame: those answers are zero.
impl CarPhysicsEnv for CraneEnv {
    fn time(&self) -> f32 {
        self.now
    }
    fn has_driver(&mut self) -> bool {
        self.has_driver
    }
    fn is_on(&mut self) -> bool {
        self.is_on
    }
    fn throttle_input(&mut self) -> f32 {
        self.crane.throttle_input
    }
    fn brake_input(&mut self) -> f32 {
        rsf_vehicle::crane::get_brake_input(&self.crane)
    }
    fn steer_input(&mut self) -> f32 {
        self.crane.steer_input
    }
    fn handbrake_input(&mut self) -> bool {
        false
    }
    fn max_drive_force(&mut self) -> f32 {
        0.0
    }
    fn max_forward_speed(&mut self) -> f32 {
        rsf_vehicle::crane_port::crane_max_forward_speed()
    }
    fn adjusted_drive_force(&mut self, _abs_speed: f32, _top_speed: f32) -> f32 {
        0.0
    }
    fn steer_speed_mod(&mut self) -> bool {
        false
    }
    fn steer_max_mult(&mut self, _speed: f32) -> f32 {
        1.0
    }
    fn modified_drag(&mut self) -> f32 {
        0.0
    }
    fn water_factor(&mut self) -> f32 {
        0.0
    }
    fn vehicle_drag_trigger(&mut self) -> Option<f32> {
        None
    }
    fn on_surface(&mut self) -> Surface {
        Surface::default()
    }
    fn time_since_last_push(&mut self) -> f32 {
        0.0
    }
    fn parent_is_vehicle(&mut self) -> bool {
        false
    }
    fn disable_wheels_when_sleeping(&mut self) -> bool {
        true
    }
    fn gravity_y(&mut self) -> f32 {
        -9.81
    }
    fn is_sleeping(&mut self) -> bool {
        self.body.asleep.unwrap_or(false)
    }
    fn wake_up(&mut self) {
        self.body.asleep = self.body.asleep.map(|_| false);
    }
    // TODO(exact): a live server's unsimulated crane keeps `None` (`WorldEnv::stationary` then keeps its flag)
    fn sleep(&mut self) {
        self.body.asleep = self.body.asleep.map(|_| true);
        self.slept = true;
    }
    fn is_kinematic(&mut self) -> bool {
        self.body.kinematic
    }
    fn set_kinematic(&mut self, on: bool) {
        self.body.kinematic = on;
    }
    fn linear_velocity(&mut self) -> V3 {
        [self.velocity.x, self.velocity.y, self.velocity.z]
    }
    fn angular_velocity(&mut self) -> V3 {
        self.body.angular_velocity
    }
    fn mass(&mut self) -> f32 {
        0.0
    }
    fn center_of_mass(&mut self) -> V3 {
        [0.0; 3]
    }
    fn set_damping(&mut self, _linear: f32, _angular: f32) {}
    fn point_velocity(&mut self, _p: V3) -> V3 {
        [0.0; 3]
    }
    fn add_force_at_position(&mut self, _force: V3, _p: V3) {}
    fn forward(&mut self) -> V3 {
        [0.0, 0.0, 1.0]
    }
    fn right(&mut self) -> V3 {
        [1.0, 0.0, 0.0]
    }
    fn inverse_transform_point(&mut self, p: V3) -> V3 {
        p
    }
    fn ground_hit(&mut self, _wheel: usize) -> Option<WheelHit> {
        unreachable!("{NO_WHEEL}")
    }
    fn wheel_origin(&mut self, _wheel: usize) -> V3 {
        unreachable!("{NO_WHEEL}")
    }
    fn wheel_up(&mut self, _wheel: usize) -> V3 {
        unreachable!("{NO_WHEEL}")
    }
    fn wheel_forward(&mut self, _wheel: usize) -> V3 {
        unreachable!("{NO_WHEEL}")
    }
    fn wheel_position(&mut self, _wheel: usize) -> V3 {
        unreachable!("{NO_WHEEL}")
    }
    fn wheel_geometry(&mut self, _wheel: usize) -> (f32, f32, f32, f32) {
        unreachable!("{NO_WHEEL}")
    }
    fn wheel_enabled(&mut self, _wheel: usize) -> bool {
        unreachable!("{NO_WHEEL}")
    }
    fn set_wheel_enabled(&mut self, _wheel: usize, _on: bool) {
        unreachable!("{NO_WHEEL}")
    }
    fn set_wheel_torques(&mut self, _wheel: usize, _motor: f32, _brake: f32, _steer: Option<f32>) {
        unreachable!("{NO_WHEEL}")
    }
    fn trace(&mut self, _origin: V3, _dir: V3, _max: f32, _mask: i32) -> Option<(V3, V3)> {
        unreachable!("{NO_WHEEL}")
    }
}

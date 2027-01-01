//! `CarPhysicsEnv` over a simulated car: its actor and WheelColliders in the PhysX scene, its transform chain, and
//! the `ICar` answers `car_px::inputs` took from the model.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::rigid::{BodyFrame, force_at_position};
use rsf_unity::arr::V3;
use rsf_unity::unity::transform::{self, Local};
use rsf_vehicle::car_physics::{CarPhysicsEnv, WheelHit};
use rsf_vehicle::terrain::Surface;

use super::car_px::Inputs;
use crate::item_physics::physx::cars;

pub struct CarEnv<'w> {
    world: &'w mut World,
    e: Entity,
    inputs: Inputs,
}

impl<'w> CarEnv<'w> {
    pub fn new(world: &'w mut World, e: Entity, inputs: Inputs) -> Self {
        CarEnv { world, e, inputs }
    }

    pub fn into_snow(self) -> Option<super::snowmobile_px::SnowIcar> {
        self.inputs.snow
    }

    fn car<R: Default>(&mut self, f: impl FnOnce(&mut rsf_physx::World, &mut cars::CarPx) -> R) -> R {
        cars::with_car(self.world, self.e, f).unwrap_or_default()
    }

    /// `f` unless the body is kinematic.
    fn dynamic(&mut self, f: impl FnOnce(&mut rsf_physx::World, &mut cars::CarPx)) {
        self.car(|px, c| {
            if !c.kinematic {
                f(px, c);
            }
        });
    }

    fn state(&self) -> rsf_physx::State {
        cars::state(self.world, self.e).unwrap_or_default()
    }

    fn chain(&self) -> Vec<Local> {
        super::ballista::pose::entity_chain(self.world, self.e)
    }

    fn wheel_chain(&mut self, i: usize) -> Vec<Local> {
        let levels = self.car(|_, c| c.rigs.get(i).map(|r| r.levels.clone()).unwrap_or_default());
        self.chain().into_iter().chain(levels).collect()
    }

    /// The actor's getGlobalPose and centre of mass.
    fn frame(&self) -> BodyFrame {
        let st = self.state();
        BodyFrame { q: rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]), p: vec(st.p), com: vec(self.inputs.center_of_mass) }
    }
}

fn arr(v: Vec3) -> V3 {
    [v.x, v.y, v.z]
}

fn vec(v: V3) -> Vec3 {
    rsf_physics::v3(v[0], v[1], v[2])
}

impl CarPhysicsEnv for CarEnv<'_> {
    fn time(&self) -> f32 {
        crate::determinism::start::time(self.world)
    }
    fn has_driver(&mut self) -> bool {
        self.inputs.has_driver
    }
    fn is_on(&mut self) -> bool {
        self.inputs.is_on
    }
    fn throttle_input(&mut self) -> f32 {
        self.inputs.throttle
    }
    fn brake_input(&mut self) -> f32 {
        self.inputs.brake
    }
    fn steer_input(&mut self) -> f32 {
        self.inputs.steer
    }
    fn handbrake_input(&mut self) -> bool {
        self.inputs.handbrake
    }
    fn max_drive_force(&mut self) -> f32 {
        self.inputs.max_drive_force
    }
    fn max_forward_speed(&mut self) -> f32 {
        self.inputs.max_forward_speed
    }
    fn handbrake_car(&mut self) -> bool {
        self.inputs.bike.is_none() && self.inputs.crane.is_none() && self.inputs.ram.is_none() && self.inputs.snow.is_none()
    }
    /// ModularCar.GetAdjustedDriveForce: the engine modules' sum, rolled off; a bike's own.
    fn adjusted_drive_force(&mut self, abs_speed: f32, top_speed: f32) -> f32 {
        if let Some(b) = self.inputs.bike {
            return rsf_vehicle::bike_port::adjusted_drive_force(&b.tune, b.health_fraction, b.flags, abs_speed, top_speed);
        }
        if let Some(max) = self.inputs.crane {
            let w = f64::from;
            let a = rsf_vehicle::module_engine::biased_lerp((1.0 - w(abs_speed) / w(top_speed)) as f32, 0.5);
            return (w(max) * w(rsf_unity::mathf::lerp(a, 1.0, self.inputs.steer.abs()))) as f32;
        }
        if let Some(r) = self.inputs.ram {
            return rsf_vehicle::ram::adjusted_drive_force(r.max, r.health_fraction, abs_speed, top_speed);
        }
        // Snowmobile.GetAdjustedDriveForce: the same statements as BaseSiegeWeapon's
        if let Some(s) = &self.inputs.snow {
            return rsf_vehicle::ram::adjusted_drive_force(s.max_drive_force, s.health_fraction, abs_speed, top_speed);
        }
        let sum = self.inputs.engines.iter().fold(0.0f32, |a, (m, max)| a + rsf_vehicle::module_engine::adjusted_drive_force(m, *max, abs_speed, top_speed));
        rsf_vehicle::ground_parts::car_roll_off_drive_force(sum)
    }
    fn steer_speed_mod(&mut self) -> bool {
        self.inputs.steer_speed_mod
    }
    fn steer_max_mult(&mut self, speed: f32) -> f32 {
        self.inputs.bike.map_or(1.0, |b| rsf_vehicle::bike_port::steer_max_mult(speed, b.burnout))
    }
    // TODO(exact): WaterFactor and TriggerVehicleDrag are not ported here
    fn modified_drag(&mut self) -> f32 {
        let (now, base) = (self.time(), self.inputs.temp_drag);
        if let Some(s) = &mut self.inputs.snow {
            let (drag, slow) = s.terrain.modified_drag(base, now);
            s.slow = Some(slow);
            return drag;
        }
        let (on, driver) = (self.inputs.is_on, self.inputs.has_driver);
        self.inputs.bike.map_or(base, |_| rsf_vehicle::bike_port::modified_drag(base, on, driver))
    }
    fn water_factor(&mut self) -> f32 {
        0.0
    }
    fn vehicle_drag_trigger(&mut self) -> Option<f32> {
        None
    }
    fn on_surface(&mut self) -> Surface {
        self.inputs.surface
    }
    fn time_since_last_push(&mut self) -> f32 {
        self.inputs.since_last_push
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
        self.state().sleeping == 1
    }
    /// Rigidbody.WakeUp (0xda85a0) and Sleep (0xdac090) return on a kinematic body, as AddForceAtPosition does.
    fn wake_up(&mut self) {
        self.dynamic(|px, c| px.wake(c.id));
    }
    fn sleep(&mut self) {
        self.dynamic(|px, c| px.sleep(c.id));
    }
    fn is_kinematic(&mut self) -> bool {
        super::modular_car::lift_hold::is_kinematic(self.world, self.e) || self.car(|_, c| c.kinematic)
    }
    fn set_kinematic(&mut self, on: bool) {
        self.car(|px, c| {
            c.kinematic = on;
            px.set_kinematic(c.id, on);
        });
    }
    fn linear_velocity(&mut self) -> V3 {
        self.state().v
    }
    fn angular_velocity(&mut self) -> V3 {
        self.state().w
    }
    fn mass(&mut self) -> f32 {
        self.inputs.mass
    }
    fn center_of_mass(&mut self) -> V3 {
        self.inputs.center_of_mass
    }
    fn set_damping(&mut self, linear: f32, angular: f32) {
        self.car(|px, c| px.set_damping(c.id, linear, angular));
    }
    /// PxRigidBodyExt::getVelocityAtPos (0x1e6ecd0): PhysX's rotate, unlike the force's.
    fn point_velocity(&mut self, p: V3) -> V3 {
        let (st, f) = (self.state(), self.frame());
        let r = vec(p) - (rsf_physics::math::physx::rotate(f.q, f.com) + f.p);
        let w = vec(st.w);
        arr(vec(st.v) + w.cross(r))
    }
    /// Unity's own SSE torque (0xda8150), not PxRigidBodyExt's; a zero force makes no PhysX call, so it doesn't wake.
    fn add_force_at_position(&mut self, force: V3, p: V3) {
        if let Some(f) = force_at_position(&self.frame(), vec(force), vec(p)) {
            self.dynamic(|px, c| c.add_force(px, arr(f.force), arr(f.torque)));
        }
    }
    fn forward(&mut self) -> V3 {
        let q = transform::world_rotation(&self.chain());
        rsf_unity::arr::rotate([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0])
    }
    fn right(&mut self) -> V3 {
        let q = transform::world_rotation(&self.chain());
        rsf_unity::arr::rotate([q.x, q.y, q.z, q.w], [1.0, 0.0, 0.0])
    }
    fn inverse_transform_point(&mut self, p: V3) -> V3 {
        arr(transform::inverse_transform_point(&self.chain(), vec(p)))
    }
    fn ground_hit(&mut self, wheel: usize) -> Option<WheelHit> {
        let h = self.car(|_, c| c.hits.get(wheel).copied())?;
        (h.in_air == 0).then_some(WheelHit { point: h.point, normal: h.normal, forward_dir: h.long_dir, sideways_dir: h.lat_dir, force: h.spring_force })
    }
    fn wheel_origin(&mut self, wheel: usize) -> V3 {
        let center = self.car(|_, c| c.rigs.get(wheel).map(|r| r.fields.center)).unwrap_or(Vec3::ZERO);
        arr(transform::transform_point(&self.wheel_chain(wheel), center))
    }
    fn wheel_up(&mut self, wheel: usize) -> V3 {
        let q = transform::world_rotation(&self.wheel_chain(wheel));
        rsf_unity::arr::rotate([q.x, q.y, q.z, q.w], [0.0, 1.0, 0.0])
    }
    fn wheel_forward(&mut self, wheel: usize) -> V3 {
        let q = transform::world_rotation(&self.wheel_chain(wheel));
        rsf_unity::arr::rotate([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0])
    }
    fn wheel_position(&mut self, wheel: usize) -> V3 {
        arr(transform::world_position(&self.wheel_chain(wheel)))
    }
    fn wheel_geometry(&mut self, wheel: usize) -> (f32, f32, f32, f32) {
        self.car(|_, c| match (c.rigs.get(wheel), c.sprung.get(wheel)) {
            (Some(r), Some(&s)) => (r.fields.radius, r.fields.suspension_distance, r.fields.target_position, s),
            _ => Default::default(),
        })
    }
    fn wheel_enabled(&mut self, wheel: usize) -> bool {
        self.car(|_, c| c.enabled.get(wheel).copied().unwrap_or(false))
    }
    fn set_wheel_enabled(&mut self, wheel: usize, on: bool) {
        self.car(|_, c| c.set_wheel_enabled(wheel, on));
    }
    fn set_wheel_torques(&mut self, wheel: usize, motor: f32, brake: f32, steer: Option<f32>) {
        self.car(|_, c| {
            if let Some(x) = c.controls.get_mut(wheel) {
                *x = (motor, brake, steer.unwrap_or(x.2));
            }
        });
    }
    fn trace(&mut self, origin: V3, dir: V3, max: f32, mask: i32) -> Option<(V3, V3)> {
        let h = crate::physics::game_port::trace_realm(self.world, vec(origin), vec(dir), 0.0, max, mask, None)?;
        Some((arr(h.point), arr(h.normal)))
    }
}

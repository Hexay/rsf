//! `BaseVehicle.DoPushAction` and its overrides: the Rigidbody calls one push makes. They land on the body PhysX holds
//! (`item_physics::physx::push`).
//! TODO(exact): without `+rsf.physx 1` no vehicle has a Rigidbody and a push moves nothing.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use crate::base::flags;
use crate::combat::player::body_forward;
use crate::entity::bounds::{eyes_position, position, world_frame};
use crate::math::rot::direction_2d;
use crate::math::unity::{normalized_v, project_on_plane};

/// UnityEngine.ForceMode of a push's calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Impulse,
    VelocityChange,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Call {
    /// `AddForce`
    Force(Vec3, Mode),
    /// `AddForceAtPosition(force, position, Impulse)`
    ForceAt(Vec3, Vec3),
    /// `AddRelativeTorque`
    RelativeTorque(Vec3, Mode),
}

/// What a push reads of the two transforms.
#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
    pub flipped: bool,
    pub player: Vec3,
    pub eyes: Vec3,
    pub body_forward: Vec3,
}

const FORWARD: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

impl Pose {
    pub fn of(world: &World, player: Entity, vehicle: Entity) -> Self {
        let (at, rotation) = world_frame(world, vehicle);
        Self {
            position: at,
            rotation,
            flipped: super::base_vehicle::is_flipped(world, vehicle),
            player: position(world, player).unwrap_or_default(),
            eyes: eyes_position(world, player),
            body_forward: body_forward(world, player),
        }
    }

    fn up(&self) -> Vec3 {
        self.rotation.rotate(Vec3::UP)
    }

    /// `transform.InverseTransformVector(v).x`; vehicles' roots are unscaled.
    fn local_x(&self, v: Vec3) -> f32 {
        self.rotation.rotate_inv(v).x
    }

    /// `ProjectOnPlane(transform.position - player.eyes.position, transform.up).normalized`
    fn away(&self) -> Vec3 {
        normalized_v(project_on_plane(self.position - self.eyes, self.up()))
    }

    /// Where the pusher faces, `up * 0.1` added.
    fn facing(&self) -> Vec3 {
        let flat = direction_2d(self.player + self.body_forward * 3.0, self.player);
        normalized_v(Vec3::UP * 0.1 + flat)
    }

    /// `transform.position + Direction2D(player, transform) * 2`
    fn near_side(&self) -> Vec3 {
        self.position + direction_2d(self.player, self.position) * 2.0
    }
}

/// port: BaseVehicle.DoPushAction — `force` is `GetPushActionForce()`.
#[crate::probe::hit]
pub fn base(p: &Pose, mass: f32, force: f32) -> Vec<Call> {
    if !p.flipped {
        return vec![Call::Force(p.away() * force, Mode::Impulse)];
    }
    let mut torque = FORWARD * (mass * 9.0);
    if p.local_x(p.position - p.player) > 0.0 {
        torque = torque * -1.0;
    }
    if p.up().y < 0.0 {
        torque = torque * -1.0;
    }
    vec![Call::RelativeTorque(torque, Mode::Impulse)]
}

/// port: Ballista.DoPushAction
#[crate::probe::hit]
pub fn ballista(p: &Pose, mass: f32) -> Vec<Call> {
    vec![Call::Force(p.away() * (mass * 2.4), Mode::Impulse)]
}

/// port: MotorRowboat.DoPushAction — less the effect (`push::boat_effect`), with BaseBoat.WakeUp's nudge.
#[crate::probe::hit]
pub fn motor_rowboat(p: &Pose, mass: f32) -> Vec<Call> {
    let mut calls = if p.flipped {
        let turn = if p.local_x(p.player - p.position) > 0.0 { -4.0 } else { 4.0 };
        vec![Call::RelativeTorque(FORWARD * turn, Mode::VelocityChange), Call::Force(Vec3::UP * 4.0, Mode::VelocityChange)]
    } else {
        let facing = p.facing();
        let along = crate::math::unity::dot_v(p.rotation.rotate(FORWARD), facing);
        let speed = (3.0 + f64::from(crate::math::mathf::inverse_lerp_exact(0.8, 1.0, along)) * 3.0) as f32;
        vec![Call::ForceAt(facing * speed * mass, p.near_side())]
    };
    calls.push(BOAT_WAKE);
    calls
}

/// port: Kayak.DoPushAction — less the effect, with BaseBoat.WakeUp's nudge.
#[crate::probe::hit]
pub fn kayak(p: &Pose, mass: f32, in_water: bool) -> Vec<Call> {
    let speed = if in_water { 5.0 * 0.75 } else { 5.0 };
    let push = if p.flipped {
        Call::RelativeTorque(FORWARD * 8.0, Mode::VelocityChange)
    } else {
        Call::ForceAt(p.facing() * speed * mass, p.position)
    };
    vec![push, BOAT_WAKE]
}

/// port: PlayerHelicopter.DoPushAction — TODO(exact): `isPushing` (0.5 s without wheel brakes): no wheeled heli has a body yet.
#[crate::probe::hit]
pub fn player_helicopter(p: &Pose, mass: f32) -> Vec<Call> {
    let forward = v3(p.body_forward.x, 0.25, p.body_forward.z);
    vec![Call::ForceAt(forward * (mass * 2.0), p.near_side()), Call::Force(Vec3::UP * 3.0, Mode::Impulse)]
}

/// `BaseBoat.WakeUp`'s AddForce.
const BOAT_WAKE: Call = Call::Force(Vec3 { x: 0.0, y: 0.1, z: 0.0 }, Mode::Impulse);

pub fn calls(world: &World, player: Entity, vehicle: Entity, mass: f32) -> Vec<Call> {
    let p = Pose::of(world, player, vehicle);
    let is = |class| super::prefab(world, vehicle).is_some_and(|i| i.is(class));
    if is("PlayerHelicopter") {
        player_helicopter(&p, mass)
    } else if is("Ballista") {
        ballista(&p, mass)
    } else if is("Kayak") {
        kayak(&p, mass, kayak_in_water(world, vehicle))
    } else if is("MotorRowboat") {
        motor_rowboat(&p, mass)
    } else {
        // port: PlayerBoat.GetPushActionForce, BaseVehicle.GetPushActionForce
        let heaviest = if is("PlayerBoat") { mass.min(1000.0) } else { mass };
        base(&p, mass, heaviest * 5.0)
    }
}

/// Kayak.IsInWater: `buoyancy.timeOutOfWater < 0.1`; one without a Buoyancy goes by its place.
fn kayak_in_water(world: &World, kayak: Entity) -> bool {
    #[cfg(feature = "physx")]
    if let Some(t) = crate::item_physics::physx::buoyancy::time_out_of_water(world, kayak) {
        return t < 0.1;
    }
    super::shore_drift::water_factor(world, kayak) > 0.0
}

/// `rigidBody.WakeUp()` if asleep, then the class's `DoPushAction` on the body PhysX holds.
#[cfg(feature = "physx")]
pub fn push(world: &mut World, player: Entity, vehicle: Entity) {
    use crate::item_physics::physx::push;
    let Some(body) = push::body(world, vehicle) else {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsPush: no Rigidbody simulated, nothing moves");
        return;
    };
    push::wake(world, vehicle, &body);
    let calls = calls(world, player, vehicle, body.mass);
    push::apply(world, &body, &calls);
    let rowboat = super::prefab(world, vehicle).is_some_and(|i| i.is("MotorRowboat"));
    if rowboat && super::base_vehicle::is_flipped(world, vehicle) {
        push::start_flip(world, vehicle);
        crate::entity::invoke_fixed::invoke_repeating_fixed_time(world, vehicle, FLIP_MONITOR);
    }
}

#[cfg(not(feature = "physx"))]
pub fn push(_: &mut World, _: Entity, _: Entity) {
    tracing::debug!(target: "rsf_server::validate", "RPC_WantsPush: no Rigidbody simulated, nothing moves");
}

pub const FLIP_MONITOR: &str = "MotorRowboat.FlipMonitor";

/// port: MotorRowboat.FlipMonitor — the roll damped as the hull comes upright, for 3 s after the push.
#[crate::probe::hit]
pub fn flip_monitor(world: &mut World, boat: Entity) {
    #[cfg(feature = "physx")]
    let since = {
        let (_, q) = world_frame(world, boat);
        let t = crate::item_physics::FIXED_DT * 8.0 * q.rotate(Vec3::UP).y;
        crate::item_physics::physx::push::damp_spin(world, boat, t)
    };
    #[cfg(not(feature = "physx"))]
    let since: Option<f32> = None;
    if since.is_none_or(|s| s > 3.0) {
        crate::entity::invoke_fixed::cancel_invoke_fixed_time(world, boat, FLIP_MONITOR);
    }
}

/// `pushWaterEffect` / `pushLandEffect` of a rowboat (Flag_Submerged) or a kayak (`IsInWater`).
pub fn boat_effect(world: &mut World, boat: Entity) {
    let Some(info) = super::prefab(world, boat) else { return };
    let wet = if info.is("MotorRowboat") {
        flags::has(world, boat, flags::RESERVED9)
    } else if info.is("Kayak") {
        kayak_in_water(world, boat)
    } else {
        return;
    };
    let field = if wet { "pushWaterEffect" } else { "pushLandEffect" };
    let path = info.fields.vehicle.as_ref().and_then(|v| v.effect(field).map(str::to_owned));
    if let Some(path) = path {
        crate::combat::effects::run_on(world, &path, boat, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
}

//! WheelCollider's native suspension frame: what Unity hands PhysX's vehicle for one wheel (research/vehicles/wheelcollider.md).

use rsf_physics::math::lossy::lossy_scale;
use rsf_physics::{Vec3, v3};

use super::transform::{Local, local_to_world_no_scale, mul_columns, mul_columns_transposed, transform_point, world_rotation};

/// A WheelCollider's serialized suspension settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelSettings {
    pub center: Vec3,
    pub radius: f32,
    pub suspension_distance: f32,
    pub target_position: f32,
    pub force_app_point_distance: f32,
}

/// One wheel's PxVehicle frame, in the rigidbody's frame relative to its centre of mass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuspensionFrame {
    /// `setWheelCentreOffset`: the wheel at rest.
    pub centre: Vec3,
    /// `setSuspForceAppPointOffset` and `setTireForceAppPointOffset`.
    pub force_app: Vec3,
    /// PxVehicleSuspensionData's travel: the scaled distance split at `targetPosition`.
    pub max_compression: f32,
    pub max_droop: f32,
    /// PxVehicleWheelData's radius, scaled (0x17375fc).
    pub radius: f32,
}

/// Unity's native wheel setup (UnityPlayer.so 0x1735c70), no managed entry — `wheel`/`body` are the wheel's and the rigidbody's transform chains (root
/// first), `com` the rigidbody's local centre of mass. The wheel goes out to world space through its full transform
/// and back through the body's unscaled frame, so the result carries the world pose's rounding: compute it at the
/// pose Unity did (when the wheel is set up or the body's mass changes).
pub fn suspension_frame(wheel: &[Local], body: &[Local], com: Vec3, w: &WheelSettings) -> SuspensionFrame {
    let lossy_y = lossy_scale(wheel.iter().map(|n| (n.rotation, n.scale)), world_rotation(wheel)).y;
    let sy = lossy_y.abs();
    let dist = (w.suspension_distance * lossy_y).abs().max(1e-5);
    let wheel_radius = (w.radius * lossy_y).abs().max(1e-5);
    let radius = wheel_radius - sy * w.force_app_point_distance;
    let (rot, pos) = local_to_world_no_scale(body);
    let c = mul_columns(&rot, com);
    let com_world = v3(c.x + pos.x, c.y + pos.y, c.z + pos.z);
    let at = transform_point(wheel, w.center);
    let l = mul_columns_transposed(&rot, v3(at.x - com_world.x, at.y - com_world.y, at.z - com_world.z));
    let rest = dist * (1.0 - w.target_position);
    let centre = v3(l.x + 0.0, l.y - rest, 0.0 + l.z);
    SuspensionFrame {
        centre,
        force_app: v3(centre.x + 0.0, centre.y - radius, 0.0 + centre.z),
        max_compression: rest,
        max_droop: dist * w.target_position,
        radius: wheel_radius,
    }
}

/// PxVehicleWheelData's MOI from the wheel's mass and scaled radius (0x17376d8), in that order.
pub fn moment_of_inertia(mass: f32, radius: f32) -> f32 {
    mass.max(1e-5) * 0.5 * radius * radius
}

/// `WheelCollider.steerAngle`'s degrees as the radians PhysX gets (0x1738020): clamped to a turn either way, 0 when
/// NaN or under 1e-5.
pub fn steer_radians(degrees: f32) -> f32 {
    let kept = if degrees.is_nan() || degrees.abs() < 1e-5 { 0.0 } else { degrees.clamp(-360.0, 360.0) };
    let turns = kept / 360.0;
    (turns + turns) * std::f32::consts::PI
}

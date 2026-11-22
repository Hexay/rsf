//! `SpinnerWheel` server state: the wheel's local rotation, its spin-down and save. The live RPC
//! path is spinner.rs (rotation not kept there). Breadth pass: unwired.

use rsf_physics::{Quat, Vec3, v3};

use crate::math::{mathf, unity};

/// `SpinnerWheel.velocity` and `wheel.localRotation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpinnerWheelState {
    pub velocity: f32,
    pub wheel_local_rotation: Quat,
}

impl Default for SpinnerWheelState {
    fn default() -> Self {
        SpinnerWheelState { velocity: 0.0, wheel_local_rotation: Quat::IDENTITY }
    }
}

/// What a frame of `Update_Server` asks of the entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpinTick {
    /// `ToggleChildEntityColliders(true)`: the wheel just stopped.
    pub enable_child_colliders: bool,
    pub send_network_update: bool,
}

/// port: SpinnerWheel.GetMaxSpinSpeed — 720°/s on SpinnerWheel.
#[crate::probe::hit]
pub fn get_max_spin_speed() -> f32 {
    720.0
}

/// port: SpinnerWheel.AllowPlayerSpins — true on SpinnerWheel (BigWheelGame: false).
#[crate::probe::hit]
pub fn allow_player_spins() -> bool {
    true
}

/// port: SpinnerWheel.ServerInit (after base) — caches `wheel.transformHandle`; no game state.
#[crate::probe::hit]
pub fn server_init() {}

/// port: SpinnerWheel.Update → Update_Server — slow down by `clamp(v/2, 0.1, 1)`/s and turn
/// about local up at `clamp(max·v, 0, max)`°/s.
#[crate::probe::hit]
pub fn update(s: &mut SpinnerWheelState, max_spin_speed: f32, delta_time: f32) -> SpinTick {
    let mut out = SpinTick::default();
    if s.velocity <= 0.0 {
        return out;
    }
    let speed = mathf::clamp(max_spin_speed * s.velocity, 0.0, max_spin_speed);
    s.velocity -= delta_time * mathf::clamp(s.velocity / 2.0, 0.1, 1.0);
    if s.velocity < 0.0 {
        s.velocity = 0.0;
        out.enable_child_colliders = true;
    }
    // TODO(exact): native Transform.Rotate(axis, angle, Space.Self) is not in rsf-unity; localRotation * AngleAxis
    s.wheel_local_rotation = unity::mul(s.wheel_local_rotation, unity::angle_axis(speed * delta_time, v3(0.0, 1.0, 0.0)));
    out.send_network_update = true;
    out
}

/// port: SpinnerWheel.Save (after base) — `spinnerWheel.spin = wheel.localRotation.eulerAngles`.
#[crate::probe::hit]
pub fn save(s: &SpinnerWheelState) -> Vec3 {
    unity::euler_angles(s.wheel_local_rotation)
}

/// port: SpinnerWheel.Load (after base) — a disk load resets the wheel to identity.
#[crate::probe::hit]
pub fn load(s: &mut SpinnerWheelState, spin: Option<Vec3>, from_disk: bool) {
    let Some(spin) = spin else { return };
    s.wheel_local_rotation = if from_disk { Quat::IDENTITY } else { unity::euler(spin) };
}

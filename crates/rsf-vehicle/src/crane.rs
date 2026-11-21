//! `MagnetCrane`'s input and animator, `BaseMagnet`'s switch and the `VacuumBreather.PidController`
//! gains. The magnet's attach/detach and the animator are the engine's ([`CraneEnv`]).

use crate::env::Env;
use crate::math::clamp;
use crate::Vehicle;

pub trait CraneEnv: Env {
    /// `BaseMagnet.OnMagnetEnabled()` / `OnMagnetDisabled()` (virtual).
    fn on_magnet_changed(&mut self, magnet: u64, enabled: bool);
    /// `animator.SetFloat(name, value)`
    fn animator_set_float(&mut self, ent: u64, name: &'static str, value: f32);
}

/// `MagnetCrane`'s input and arm state fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crane {
    pub brake_input: f32,
    pub handbrake_on: bool,
    pub extension_arm_state: f32,
    pub raise_arm_state: f32,
    pub yaw_state: f32,
}

impl Default for Crane {
    fn default() -> Self {
        Self { brake_input: 0.0, handbrake_on: true, extension_arm_state: 0.0, raise_arm_state: 0.0, yaw_state: 0.0 }
    }
}

/// port: MagnetCrane.GetBrakeInput()
pub fn get_brake_input(c: &Crane) -> f32 {
    if c.handbrake_on { 1.0 } else { c.brake_input }
}

/// port: MagnetCrane.UpdateAnimator(Single)
pub fn update_animator(env: &mut dyn CraneEnv, ent: u64, c: &Crane) {
    env.animator_set_float(ent, "Arm_01", c.extension_arm_state);
    env.animator_set_float(ent, "Arm_02", c.raise_arm_state);
    env.animator_set_float(ent, "Yaw", c.yaw_state);
}

/// `BaseMagnet`'s state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Magnet {
    pub id: u64,
    pub is_on: bool,
    pub associated_player: Option<u64>,
    /// `magnetFlag`
    pub flag: i32,
}

/// port: BaseMagnet.SetMagnetEnabled(Boolean,BasePlayer) — `owner`: `entityOwner`.
pub fn set_magnet_enabled(env: &mut dyn CraneEnv, m: &mut Magnet, owner: Option<&mut Vehicle>, wants_on: bool, for_player: Option<u64>) {
    if m.is_on == wants_on {
        return;
    }
    m.associated_player = for_player;
    m.is_on = wants_on;
    env.on_magnet_changed(m.id, m.is_on);
    if let Some(o) = owner {
        let (on, off) = if m.is_on { (m.flag, 0) } else { (0, m.flag) };
        env.set_flags(o, on, off);
    }
}

/// `VacuumBreather.PidController`'s gains and integral.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pid {
    pub integral_max: f32,
    pub integral: f32,
    pub kp: f32,
    pub ki: f32,
    pub kd: f32,
}

/// The setters' `ArgumentOutOfRangeException`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeGain(pub &'static str);

impl Pid {
    /// port: VacuumBreather.PidController.set_Kp(Single)
    pub fn set_kp(&mut self, value: f32) -> Result<(), NegativeGain> {
        if value < 0.0 {
            return Err(NegativeGain("Kp must be a non-negative number."));
        }
        self.kp = value;
        Ok(())
    }

    /// port: VacuumBreather.PidController.set_Ki(Single)
    pub fn set_ki(&mut self, value: f32) -> Result<(), NegativeGain> {
        if value < 0.0 {
            return Err(NegativeGain("Ki must be a non-negative number."));
        }
        self.ki = value;
        self.integral_max = 1000.0 / self.ki;
        self.integral = clamp(self.integral, -self.integral_max, self.integral_max);
        Ok(())
    }

    /// port: VacuumBreather.PidController.set_Kd(Single)
    pub fn set_kd(&mut self, value: f32) -> Result<(), NegativeGain> {
        if value < 0.0 {
            return Err(NegativeGain("Kd must be a non-negative number."));
        }
        self.kd = value;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ki_bounds_the_integral() {
        let mut p = Pid { integral: 600.0, ..Default::default() };
        assert_eq!(p.set_ki(2.0), Ok(()));
        assert_eq!((p.integral_max, p.integral), (500.0, 500.0));
        assert!(p.set_kd(-1.0).is_err());
    }

    #[test]
    fn brake_is_full_on_handbrake() {
        let mut c = Crane { brake_input: 0.3, ..Default::default() };
        assert_eq!(get_brake_input(&c), 1.0);
        c.handbrake_on = false;
        assert_eq!(get_brake_input(&c), 0.3);
    }
}

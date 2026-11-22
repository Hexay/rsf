//! `VacuumBreather.PidController` outputs and `PidQuaternionController` (VacuumBreather/*.cs).
//! Breadth pass: unwired. Float expressions evaluate in double and round at the store (Mono).

use rsf_physics::{Quat, Vec3, quat, v3};
use rsf_unity::mathf::clamp;
use rsf_unity::unity::{inverse, mul};

use crate::crane::{NegativeGain, Pid};

const MAX_OUTPUT: f32 = 1000.0;

impl Pid {
    /// port: VacuumBreather.PidController.get_Kp
    pub fn get_kp(&self) -> f32 {
        self.kp
    }

    /// port: VacuumBreather.PidController.get_Ki
    pub fn get_ki(&self) -> f32 {
        self.ki
    }

    /// port: VacuumBreather.PidController.get_Kd
    pub fn get_kd(&self) -> f32 {
        self.kd
    }

    /// `new PidController(kp, ki, kd)`: the setters, then `_integralMax = 1000 / Ki`.
    pub fn new(kp: f32, ki: f32, kd: f32) -> Result<Self, NegativeGain> {
        if kp < 0.0 {
            return Err(NegativeGain("kp must be a non-negative number."));
        }
        if ki < 0.0 {
            return Err(NegativeGain("ki must be a non-negative number."));
        }
        if kd < 0.0 {
            return Err(NegativeGain("kd must be a non-negative number."));
        }
        let mut p = Pid::default();
        p.set_kp(kp)?;
        p.set_ki(ki)?;
        p.set_kd(kd)?;
        p.integral_max = MAX_OUTPUT / p.ki;
        Ok(p)
    }

    /// port: VacuumBreather.PidController.ComputeOutput
    pub fn compute_output(&mut self, error: f32, delta: f32, delta_time: f32) -> f32 {
        self.integral = (f64::from(self.integral) + f64::from(error) * f64::from(delta_time)) as f32;
        self.integral = clamp(self.integral, -self.integral_max, self.integral_max);
        let num = delta / delta_time;
        let out = f64::from(self.kp) * f64::from(error) + f64::from(self.ki) * f64::from(self.integral) + f64::from(self.kd) * f64::from(num);
        clamp(out as f32, -MAX_OUTPUT, MAX_OUTPUT)
    }
}

/// `VacuumBreather.PidQuaternionController`: one `PidController` per component (x, y, z, w).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PidQuat(pub [Pid; 4]);

impl PidQuat {
    pub fn new(kp: f32, ki: f32, kd: f32) -> Result<Self, NegativeGain> {
        let p = Pid::new(kp, ki, kd)?;
        Ok(PidQuat([p; 4]))
    }

    /// port: VacuumBreather.PidQuaternionController.get_Kp
    pub fn get_kp(&self) -> f32 {
        self.0[0].kp
    }

    /// port: VacuumBreather.PidQuaternionController.set_Kp
    pub fn set_kp(&mut self, value: f32) -> Result<(), NegativeGain> {
        if value < 0.0 {
            return Err(NegativeGain("Kp must be a non-negative number."));
        }
        self.0.iter_mut().try_for_each(|p| p.set_kp(value))
    }

    /// port: VacuumBreather.PidQuaternionController.set_Ki
    pub fn set_ki(&mut self, value: f32) -> Result<(), NegativeGain> {
        if value < 0.0 {
            return Err(NegativeGain("Ki must be a non-negative number."));
        }
        self.0.iter_mut().try_for_each(|p| p.set_ki(value))
    }

    /// port: VacuumBreather.PidQuaternionController.set_Kd
    pub fn set_kd(&mut self, value: f32) -> Result<(), NegativeGain> {
        if value < 0.0 {
            return Err(NegativeGain("Kd must be a non-negative number."));
        }
        self.0.iter_mut().try_for_each(|p| p.set_kd(value))
    }

    /// port: VacuumBreather.PidQuaternionController.ComputeOutput
    fn compute_output(&mut self, error: Quat, delta: Quat, delta_time: f32) -> Quat {
        let x = self.0[0].compute_output(error.x, delta.x, delta_time);
        let y = self.0[1].compute_output(error.y, delta.y, delta_time);
        let z = self.0[2].compute_output(error.z, delta.z, delta_time);
        let w = self.0[3].compute_output(error.w, delta.w, delta_time);
        quat(x, y, z, w)
    }

    /// port: VacuumBreather.PidQuaternionController.ComputeRequiredAngularAcceleration
    pub fn compute_required_angular_acceleration(&mut self, current: Quat, desired: Quat, angular_velocity: Vec3, delta_time: f32) -> Vec3 {
        let q = required_rotation(current, desired);
        let error = subtract(Quat::IDENTITY, q);
        let delta = mul(to_euler_angle_quaternion(angular_velocity), q);
        let m = required_matrix(q);
        let out = multiply_as_vector(&m, self.compute_output(error, delta, delta_time));
        let r = mul(multiply(out, -2.0), inverse(q));
        v3(r.x, r.y, r.z)
    }
}

/// The 4×4 `matrix4x` of ComputeRequiredAngularAcceleration, rows m0*..m3*.
fn required_matrix(q: Quat) -> [[f32; 4]; 4] {
    let (x, y, z, w) = (f64::from(q.x), f64::from(q.y), f64::from(q.z), f64::from(q.w));
    let r = |a: [f64; 3], b: [f64; 3]| (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) as f32;
    [
        [r([-x, -y, -z], [-x, -y, -z]), r([-x, -y, -z], [w, -z, y]), r([-x, -y, -z], [z, w, -x]), r([-x, -y, -z], [-y, x, w])],
        [r([w, -z, y], [-x, -y, -z]), r([w, -z, y], [w, -z, y]), r([w, -z, y], [z, w, -x]), r([w, -z, y], [-y, x, w])],
        [r([z, w, -x], [-x, -y, -z]), r([z, w, -x], [w, -z, y]), r([z, w, -x], [z, w, -x]), r([z, w, -x], [-y, x, w])],
        [r([-y, x, w], [-x, -y, -z]), r([-y, x, w], [w, -z, y]), r([-y, x, w], [z, w, -x]), r([-y, x, w], [-y, x, w])],
    ]
}

/// port: VacuumBreather.PidQuaternionController.MultiplyAsVector — `(w, x, y, z)` through the matrix.
pub fn multiply_as_vector(m: &[[f32; 4]; 4], q: Quat) -> Quat {
    let v = [q.w, q.x, q.y, q.z].map(f64::from);
    // TODO(exact): Matrix4x4 * Vector4 is UnityEngine.CoreModule (not in out/decomp); row·v in double assumed
    let row = |i: usize| (0..4).map(|j| f64::from(m[i][j]) * v[j]).sum::<f64>() as f32;
    let (x, y, z, w) = (row(0), row(1), row(2), row(3));
    quat(y, z, w, x)
}

/// port: VacuumBreather.PidQuaternionController.ToEulerAngleQuaternion
pub fn to_euler_angle_quaternion(e: Vec3) -> Quat {
    quat(e.x, e.y, e.z, 0.0)
}

/// port: VacuumBreather.QuaternionExtensions.Multiply
pub fn multiply(q: Quat, s: f32) -> Quat {
    let s = f64::from(s);
    quat((f64::from(q.x) * s) as f32, (f64::from(q.y) * s) as f32, (f64::from(q.z) * s) as f32, (f64::from(q.w) * s) as f32)
}

/// port: VacuumBreather.QuaternionExtensions.RequiredRotation
pub fn required_rotation(from: Quat, to: Quat) -> Quat {
    let r = mul(to, inverse(from));
    if r.w < 0.0 { quat(-r.x, -r.y, -r.z, -r.w) } else { r }
}

/// port: VacuumBreather.QuaternionExtensions.Subtract
pub fn subtract(a: Quat, b: Quat) -> Quat {
    let d = |a: f32, b: f32| (f64::from(a) - f64::from(b)) as f32;
    quat(d(a.x, b.x), d(a.y, b.y), d(a.z, b.z), d(a.w, b.w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_clamps_and_integrates() {
        let Ok(mut p) = Pid::new(1.0, 0.5, 0.0) else { panic!("non-negative gains") };
        assert_eq!(p.integral_max, 2000.0);
        assert_eq!(p.compute_output(2.0, 0.0, 0.5), 2.5);
        assert_eq!(p.integral, 1.0);
        assert_eq!(p.compute_output(5000.0, 0.0, 1.0), 1000.0);
        assert!(Pid::new(-1.0, 1.0, 1.0).is_err());
    }

    #[test]
    fn required_rotation_keeps_w_positive() {
        let r = required_rotation(Quat::IDENTITY, quat(0.0, 0.0, 0.0, -1.0));
        assert_eq!(r, quat(-0.0, -0.0, -0.0, 1.0));
    }

    #[test]
    fn at_target_no_acceleration() {
        let Ok(mut c) = PidQuat::new(1.0, 0.0, 0.0) else { panic!("non-negative gains") };
        let a = c.compute_required_angular_acceleration(Quat::IDENTITY, Quat::IDENTITY, Vec3::ZERO, 0.1);
        assert_eq!(a, Vec3::ZERO);
    }
}

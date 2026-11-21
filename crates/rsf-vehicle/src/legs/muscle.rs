//! `FIMSpace.FTools.FMuscle_*`: the spring motors the hips and hub bones are smoothed with.

use rsf_unity::mathf;

use super::{Quat, Vec3, quat, v3};

/// `FMuscle_Motor`: `FMuscle_Float` (`GetDiff` = `desired - current`) or, `angle`, `FMuscle_Angle`
/// (`Mathf.DeltaAngle`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motor {
    pub angle: bool,
    procedural_value: f32,
    damping_acceleration: f32,
    dynamic_acceleration: f32,
    acceleration_sign: f32,
    pub out_value: f32,
}

impl Motor {
    /// port: FIMSpace.FTools.FMuscle_Motor.Initialize(Single)
    pub fn initialize(&mut self, init: f32) {
        self.out_value = init;
        self.procedural_value = init;
        self.damping_acceleration = 0.0;
        self.dynamic_acceleration = 0.0;
        self.acceleration_sign = 0.0;
    }

    /// port: FIMSpace.FTools.FMuscle_Motor.Update(Single,Single,Single,Single,Single,Single,Single)
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, mut delta: f32, current: f32, desired: f32, acceleration: f32, acceleration_limit: f32, damping: f32, brake_power: f32) {
        let w = f64::from;
        let diff = if self.angle { mathf::delta_angle(current, desired) } else { desired - current };
        self.acceleration_sign = mathf::sign(diff);
        self.damping_acceleration = diff;
        self.damping_acceleration = mathf::clamp(self.damping_acceleration, 0.0 - damping, damping) * damping;
        let mut num = self.damping_acceleration * delta;
        if diff > 0.0 {
            if num > diff {
                num = diff;
            }
        } else if num < diff {
            num = diff;
        }
        self.procedural_value += num;
        let mut num2 = 1.0f32;
        if mathf::sign(self.dynamic_acceleration) != self.acceleration_sign {
            num2 = (1.0 + w(diff.abs()) / ((1.0 - w(brake_power)) * 10.0 + 8.0)) as f32;
        }
        let mut num3 = diff;
        if num3 < 0.0 {
            num3 = 0.0 - num3;
        }
        let num4 = (5.0 + (1.0 - w(brake_power)) * 85.0) as f32;
        if num3 < num4 {
            num2 *= mathf::min(1.0, num3 / num4);
        }
        if num2 < 0.0 {
            num2 = 0.0 - num2;
        }
        if delta > 0.04 {
            delta = 0.04;
        }
        self.dynamic_acceleration = (w(self.dynamic_acceleration) + w(acceleration) * w(self.acceleration_sign) * w(delta) * w(num2)) as f32;
        self.dynamic_acceleration = mathf::clamp(self.dynamic_acceleration, 0.0 - acceleration_limit, acceleration_limit);
        if self.dynamic_acceleration < 5e-6 && self.dynamic_acceleration > -5e-6 {
            self.dynamic_acceleration = 0.0;
        }
        self.procedural_value = (w(self.procedural_value) + w(self.dynamic_acceleration) * w(delta)) as f32;
        self.out_value = self.procedural_value;
    }

    /// `FMuscle_Motor.OverrideValue`
    pub fn override_value(&mut self, v: f32) {
        self.procedural_value = v;
    }
}

/// `FMuscle_Vector3`'s serialized settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MuscleSettings {
    pub acceleration: f32,
    pub acceleration_limit: f32,
    pub damping: f32,
    pub brake_power: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MuscleV3 {
    pub settings: MuscleSettings,
    pub desired_position: Vec3,
    axes: [Motor; 3],
    pub procedural_position: Vec3,
    pub initialized: bool,
}

impl MuscleV3 {
    pub fn new(settings: MuscleSettings) -> Self {
        Self { settings, desired_position: Vec3::ZERO, axes: [Motor::default(); 3], procedural_position: Vec3::ZERO, initialized: false }
    }

    /// port: FIMSpace.FTools.FMuscle_Vector3.Initialize(Vector3)
    pub fn initialize(&mut self, init: Vec3) {
        self.axes = [Motor::default(); 3];
        self.axes[0].initialize(init.x);
        self.axes[1].initialize(init.y);
        self.axes[2].initialize(init.z);
        self.procedural_position = init;
        self.initialized = true;
    }

    /// port: FIMSpace.FTools.FMuscle_Vector3.Update(Single,Vector3)
    pub fn update(&mut self, delta: f32, desired: Vec3) -> Vec3 {
        let s = self.settings;
        let p = self.procedural_position;
        self.axes[0].update(delta, p.x, desired.x, s.acceleration, s.acceleration_limit, s.damping, s.brake_power);
        self.axes[1].update(delta, p.y, desired.y, s.acceleration, s.acceleration_limit, s.damping, s.brake_power);
        self.axes[2].update(delta, p.z, desired.z, s.acceleration, s.acceleration_limit, s.damping, s.brake_power);
        self.procedural_position = v3(self.axes[0].out_value, self.axes[1].out_value, self.axes[2].out_value);
        self.procedural_position
    }

    /// port: FIMSpace.FTools.FMuscle_Vector3.OverrideProceduralPosition(Vector3)
    pub fn override_procedural_position(&mut self, p: Vec3) {
        self.procedural_position = p;
        self.desired_position = p;
        self.axes[0].override_value(p.x);
        self.axes[1].override_value(p.y);
        self.axes[2].override_value(p.z);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MuscleQ {
    pub settings: MuscleSettings,
    pub desired_rotation: Quat,
    axes: [Motor; 4],
    pub procedural_rotation: Quat,
}

impl MuscleQ {
    pub fn new(settings: MuscleSettings) -> Self {
        Self { settings, desired_rotation: Quat::IDENTITY, axes: [Motor::default(); 4], procedural_rotation: Quat::IDENTITY }
    }

    /// port: FIMSpace.FTools.FMuscle_Quaternion.Initialize(Quaternion)
    pub fn initialize(&mut self, init: Quat) {
        self.axes = [Motor::default(); 4];
        for (m, v) in self.axes.iter_mut().zip([init.x, init.y, init.z, init.w]) {
            m.initialize(v);
        }
        self.procedural_rotation = init;
    }

    /// `FMuscle_Quaternion.Update(float, Quaternion)`
    pub fn update(&mut self, delta: f32, desired: Quat) {
        let s = self.settings;
        let p = self.procedural_rotation;
        for (m, (c, d)) in self.axes.iter_mut().zip([(p.x, desired.x), (p.y, desired.y), (p.z, desired.z), (p.w, desired.w)]) {
            m.update(delta, c, d, s.acceleration, s.acceleration_limit, s.damping, s.brake_power);
        }
        let [x, y, z, w] = self.axes.map(|m| m.out_value);
        self.procedural_rotation = quat(x, y, z, w);
    }

    /// port: FIMSpace.FTools.FMuscle_Quaternion.OverrideProceduralRotation(Quaternion)
    pub fn override_procedural_rotation(&mut self, q: Quat) {
        self.procedural_rotation = q;
        self.desired_rotation = q;
        for (m, v) in self.axes.iter_mut().zip([q.x, q.y, q.z, q.w]) {
            m.override_value(v);
        }
    }
}

/// `FMuscle_Eulers` (the hips impulse rotation muscle), default settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eulers {
    pub settings: MuscleSettings,
    axes: [Motor; 3],
    pub procedural_euler_angles: Vec3,
}

impl Default for Eulers {
    fn default() -> Self {
        let m = Motor { angle: true, ..Motor::default() };
        let settings = MuscleSettings { acceleration: 5000.0, acceleration_limit: 1000.0, damping: 10.0, brake_power: 0.2 };
        Self { settings, axes: [m; 3], procedural_euler_angles: Vec3::ZERO }
    }
}

impl Eulers {
    /// port: FIMSpace.FTools.FMuscle_Eulers.Initialize(Vector3)
    pub fn initialize(&mut self, init: Vec3) {
        self.axes = [Motor { angle: true, ..Motor::default() }; 3];
        self.axes[0].initialize(init.x);
        self.axes[1].initialize(init.y);
        self.axes[2].initialize(init.z);
        self.procedural_euler_angles = init;
    }

    /// `FMuscle_Eulers.Update(float, Vector3)`
    pub fn update(&mut self, delta: f32, desired: Vec3) -> Vec3 {
        let s = self.settings;
        let p = self.procedural_euler_angles;
        self.axes[0].update(delta, p.x, desired.x, s.acceleration, s.acceleration_limit, s.damping, s.brake_power);
        self.axes[1].update(delta, p.y, desired.y, s.acceleration, s.acceleration_limit, s.damping, s.brake_power);
        self.axes[2].update(delta, p.z, desired.z, s.acceleration, s.acceleration_limit, s.damping, s.brake_power);
        self.procedural_euler_angles = v3(self.axes[0].out_value, self.axes[1].out_value, self.axes[2].out_value);
        self.procedural_euler_angles
    }
}

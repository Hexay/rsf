//! A WheelCollider's tyres (`cpp/tire.cpp`, research/vehicles/wheelcollider.md § Tyres).

use std::ffi::c_void;

use crate::vehicle::Vehicle;

/// WheelFrictionCurve
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Friction {
    pub extremum_slip: f32,
    pub extremum_value: f32,
    pub asymptote_slip: f32,
    pub asymptote_value: f32,
    pub stiffness: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tire {
    pub forward: Friction,
    pub sideways: Friction,
}

impl Tire {
    /// Both curves' stiffness.
    pub fn stiff(mut self, stiffness: f32) -> Self {
        (self.forward.stiffness, self.sideways.stiffness) = (stiffness, stiffness);
        self
    }
}

unsafe extern "C" {
    fn rsfpx_vehicle_tire(v: *mut c_void, i: u32, tire: *const Tire);
    fn rsfpx_vehicle_substeps(v: *mut c_void, threshold: f32, below: u32, above: u32);
    fn rsfpx_tire_force(t: *const Tire, long_slip: f32, lat_slip: f32, radius: f32, load: f32, out: *mut f32);
}

impl Vehicle {
    /// Wheel `i`'s; a new vehicle's have no friction.
    pub fn set_tire(&mut self, i: usize, tire: &Tire) {
        assert!(i < self.n, "wheel {i} of {}", self.n);
        unsafe { rsfpx_vehicle_tire(self.raw, i as u32, tire) }
    }

    /// `WheelCollider.ConfigureVehicleSubsteps`; a new vehicle has CarPhysics' (1000, 1, 1), Unity's default is (5, 5, 1).
    pub fn set_substeps(&mut self, threshold: f32, below: u32, above: u32) {
        unsafe { rsfpx_vehicle_substeps(self.raw, threshold, below, above) }
    }
}

/// Wheel torque, forward force, sideways force, aligning moment.
pub fn force(t: &Tire, long_slip: f32, lat_slip: f32, radius: f32, load: f32) -> [f32; 4] {
    let mut out = [0.0; 4];
    unsafe { rsfpx_tire_force(t, long_slip, lat_slip, radius, load, out.as_mut_ptr()) };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tools/unity-native/physx_oracle.c`'s `tf` lines, each followed by Unity's answer.
    #[test]
    fn tire_force_is_unitys() {
        let mut n = 0;
        for line in include_str!("../data/tire-cases.txt").lines() {
            let w: Vec<u32> = line.split_whitespace().skip(1).map(|h| u32::from_str_radix(h, 16).expect("hex")).collect();
            let v: Vec<f32> = w.iter().map(|&b| f32::from_bits(b)).collect();
            let curve = |a: usize| Friction { extremum_slip: v[a], extremum_value: v[a + 1], asymptote_slip: v[a + 2], asymptote_value: v[a + 3], stiffness: v[a + 4] };
            let got = force(&Tire { forward: curve(0), sideways: curve(5) }, v[10], v[11], v[12], v[13]);
            assert_eq!(got.map(f32::to_bits), w[14..18], "{line}");
            n += 1;
        }
        assert_eq!(n, 1000);
    }
}

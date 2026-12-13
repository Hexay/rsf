//! Joints between bodies (`cpp/joints.cpp`): a stock PxD6Joint given Unity's live D6JointData.

use std::ffi::c_void;

use crate::World;

unsafe extern "C" {
    fn rsfpx_d6_joint(w: *mut c_void, a: u32, b: u32, local: *const f32, data: *const u32, n: u32, flags: u32, break_force: f32, break_torque: f32)
    -> *mut c_void;
    fn rsfpx_joint_free(j: *mut c_void);
    fn rsfpx_joint_raw(j: *mut c_void, which: u32, out: *mut u32, n: u32) -> u32;
}

/// A joint; released on drop (before its world).
pub struct Joint(*mut c_void);

impl Drop for Joint {
    fn drop(&mut self) {
        unsafe { rsfpx_joint_free(self.0) }
    }
}

/// What `Joint::raw` reads.
#[derive(Clone, Copy)]
pub enum Raw {
    Object = 0,
    Constraint = 1,
    Data = 2,
}

impl Joint {
    /// `n` raw words of the joint object, its PxConstraint or its D6JointData.
    pub fn raw(&self, which: Raw, n: usize) -> Vec<u32> {
        let mut out = vec![0u32; n];
        unsafe { rsfpx_joint_raw(self.0, which as u32, out.as_mut_ptr(), n as u32) };
        out
    }
}

/// A D6 joint as Unity's PhysX holds it: `data` its D6JointData (raw words), `flags` its PxConstraintFlags.
pub struct D6 {
    /// Each actor's joint frame (q xyzw, p xyz): the data's c2b is derived from these at every prepare.
    pub local: [[f32; 7]; 2],
    pub data: Vec<u32>,
    pub flags: u16,
    pub break_force: f32,
    pub break_torque: f32,
}

impl World {
    /// `d` from body `a` to body `b` (None: the world).
    pub fn d6_joint(&mut self, a: u32, b: Option<u32>, d: &D6) -> Option<Joint> {
        let j = unsafe {
            let local: Vec<f32> = d.local.concat();
            rsfpx_d6_joint(self.0, a, b.unwrap_or(u32::MAX), local.as_ptr(), d.data.as_ptr(), d.data.len() as u32, u32::from(d.flags), d.break_force, d.break_torque)
        };
        (!j.is_null()).then_some(Joint(j))
    }
}

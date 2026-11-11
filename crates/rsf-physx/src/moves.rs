//! Moving actors already in the scene (`cpp/moves.cpp`): a static or body follows its entity's
//! transform as Unity syncs it, and sleep control.

use std::ffi::c_void;

use crate::World;

unsafe extern "C" {
    fn rsfpx_set_static_pose(w: *mut c_void, id: u32, pose: *const f32);
    fn rsfpx_set_body_pose(w: *mut c_void, id: u32, pose: *const f32, wake: u32);
    fn rsfpx_kinematic_target(w: *mut c_void, id: u32, pose: *const f32);
    fn rsfpx_set_kinematic(w: *mut c_void, id: u32, on: u32);
    fn rsfpx_add_velocity_change(w: *mut c_void, id: u32, dv: *const f32);
    fn rsfpx_sleep(w: *mut c_void, id: u32);
    fn rsfpx_wake(w: *mut c_void, id: u32);
}

impl World {
    /// `PxRigidStatic::setGlobalPose`: wakes no body touching it.
    pub fn set_static_pose(&mut self, id: u32, pose: [f32; 7]) {
        unsafe { rsfpx_set_static_pose(self.0, id, pose.as_ptr()) }
    }

    /// `PxRigidDynamic::setGlobalPose` (a teleport).
    pub fn set_body_pose(&mut self, id: u32, pose: [f32; 7], wake: bool) {
        unsafe { rsfpx_set_body_pose(self.0, id, pose.as_ptr(), u32::from(wake)) }
    }

    /// Where a kinematic body moves at the next step.
    pub fn kinematic_target(&mut self, id: u32, pose: [f32; 7]) {
        unsafe { rsfpx_kinematic_target(self.0, id, pose.as_ptr()) }
    }

    pub fn set_kinematic(&mut self, id: u32, on: bool) {
        unsafe { rsfpx_set_kinematic(self.0, id, u32::from(on)) }
    }

    /// `PxRigidBody::addForce(dv, eVELOCITY_CHANGE)` (`Rigidbody.AddForce(dv, ForceMode.VelocityChange)`).
    pub fn add_velocity_change(&mut self, id: u32, dv: [f32; 3]) {
        unsafe { rsfpx_add_velocity_change(self.0, id, dv.as_ptr()) }
    }

    /// `PxRigidDynamic::putToSleep` (`Rigidbody.Sleep`).
    pub fn sleep(&mut self, id: u32) {
        unsafe { rsfpx_sleep(self.0, id) }
    }

    /// `PxRigidDynamic::wakeUp` (`Rigidbody.WakeUp`).
    pub fn wake(&mut self, id: u32) {
        unsafe { rsfpx_wake(self.0, id) }
    }
}

//! Moving actors already in the scene (`cpp/moves.cpp`): a static or body follows its entity's
//! transform as Unity syncs it, and sleep control.

use std::ffi::c_void;

use crate::World;

unsafe extern "C" {
    fn rsfpx_set_static_pose(w: *mut c_void, id: u32, pose: *const f32);
    fn rsfpx_set_body_pose(w: *mut c_void, id: u32, pose: *const f32, wake: u32);
    fn rsfpx_kinematic_target(w: *mut c_void, id: u32, pose: *const f32);
    fn rsfpx_set_shape_pose(w: *mut c_void, id: u32, index: u32, pose: *const f32);
    fn rsfpx_set_kinematic(w: *mut c_void, id: u32, on: u32);
    fn rsfpx_add_velocity_change(w: *mut c_void, id: u32, dv: *const f32);
    fn rsfpx_set_velocity(w: *mut c_void, id: u32, v: *const f32, av: *const f32);
    fn rsfpx_add_force_torque(w: *mut c_void, id: u32, f: *const f32, t: *const f32, mode: u32);
    fn rsfpx_set_damping(w: *mut c_void, id: u32, linear: f32, angular: f32);
    fn rsfpx_sleep(w: *mut c_void, id: u32);
    fn rsfpx_wake(w: *mut c_void, id: u32);
}

impl World {
    /// Body `id`'s shape `index` (attach order) to `pose` (setLocalPose normalizes it), no mass rerun: a moved collider
    /// of a Rigidbody whose tensor and centre of mass are explicit (`move_shape` reruns it).
    pub fn set_shape_pose(&mut self, id: u32, index: u32, pose: [f32; 7]) {
        unsafe { rsfpx_set_shape_pose(self.0, id, index, pose.as_ptr()) }
    }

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

    /// `addForce(f, mode)` then `addTorque(t, mode)` (PxForceMode: 0 force, 1 impulse, 2 velocity change, 3 acceleration).
    pub fn add_force_torque(&mut self, id: u32, f: [f32; 3], t: [f32; 3], mode: u32) {
        unsafe { rsfpx_add_force_torque(self.0, id, f.as_ptr(), t.as_ptr(), mode) }
    }

    /// `setLinearVelocity` + `setAngularVelocity`, no wake.
    pub fn set_velocity(&mut self, id: u32, v: [f32; 3], av: [f32; 3]) {
        unsafe { rsfpx_set_velocity(self.0, id, v.as_ptr(), av.as_ptr()) }
    }

    /// `PxRigidBody::addForce(dv, eVELOCITY_CHANGE)` (`Rigidbody.AddForce(dv, ForceMode.VelocityChange)`).
    pub fn add_velocity_change(&mut self, id: u32, dv: [f32; 3]) {
        unsafe { rsfpx_add_velocity_change(self.0, id, dv.as_ptr()) }
    }

    /// `PxRigidDynamic::putToSleep` (`Rigidbody.Sleep`).
    /// `Rigidbody.linearDamping` / `angularDamping`.
    pub fn set_damping(&mut self, id: u32, linear: f32, angular: f32) {
        unsafe { rsfpx_set_damping(self.0, id, linear, angular) }
    }

    pub fn sleep(&mut self, id: u32) {
        unsafe { rsfpx_sleep(self.0, id) }
    }

    /// `PxRigidDynamic::wakeUp` (`Rigidbody.WakeUp`).
    pub fn wake(&mut self, id: u32) {
        unsafe { rsfpx_wake(self.0, id) }
    }
}

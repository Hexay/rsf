//! Joints between bodies (`cpp/joints.cpp`): a stock PxD6Joint given Unity's live D6JointData.

use std::ffi::c_void;

use crate::World;

unsafe extern "C" {
    fn rsfpx_d6_joint(w: *mut c_void, a: u32, b: u32, local: *const f32, data: *const u32, n: u32, flags: u32, break_force: f32, break_torque: f32)
    -> *mut c_void;
    fn rsfpx_revolute_joint(w: *mut c_void, a: u32, b: u32, local: *const f32, v: *const f32, flags: u32, break_force: f32, break_torque: f32) -> *mut c_void;
    fn rsfpx_joint_free(j: *mut c_void);
    fn rsfpx_joint_break_force(j: *mut c_void, force: f32);
    fn rsfpx_joint_break(j: *mut c_void, force: f32, torque: f32);
    fn rsfpx_d6_twist_drive(j: *mut c_void, stiffness: f32, damping: f32, limit: f32, acceleration: u32);
    fn rsfpx_joint_broken(j: *mut c_void) -> u32;
    fn rsfpx_joint_raw(j: *mut c_void, which: u32, out: *mut u32, n: u32) -> u32;
    fn rsfpx_joint_set_id(j: *mut c_void, id: u32) -> u32;
}

/// A joint; released on drop, which must come before its world's and, once given an id, before a body of it leaves.
pub struct Joint {
    raw: *mut c_void,
    /// The scene's own constraint id, while another is given.
    own_id: Option<u32>,
}

impl Drop for Joint {
    fn drop(&mut self) {
        unsafe {
            if let Some(id) = self.own_id {
                rsfpx_joint_set_id(self.raw, id);
            }
            rsfpx_joint_free(self.raw);
        }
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
        unsafe { rsfpx_joint_raw(self.raw, which as u32, out.as_mut_ptr(), n as u32) };
        out
    }

    pub fn set_break_force(&mut self, force: f32) {
        unsafe { rsfpx_joint_break_force(self.raw, force) };
    }

    pub fn set_break(&mut self, force: f32, torque: f32) {
        unsafe { rsfpx_joint_break(self.raw, force, torque) };
    }

    /// `HingeJoint.useSpring` of a hinge made with a spring (`Hinge::join`'s D6): its spring and damper, None without.
    /// Gotcha: only for a D6 joint; PhysX is handed the pointer as one.
    pub fn set_twist_drive(&mut self, spring: Option<(f32, f32)>) {
        let (stiffness, damping) = spring.unwrap_or_default();
        let on = spring.is_some();
        unsafe { rsfpx_d6_twist_drive(self.raw, stiffness, damping, if on { f32::MAX } else { 0.0 }, u32::from(on)) };
    }

    /// Whether a step's force broke it.
    pub fn broken(&self) -> bool {
        unsafe { rsfpx_joint_broken(self.raw) != 0 }
    }

    /// The id its constraint is solved by (`given_ids`).
    pub fn set_constraint_id(&mut self, id: u32) {
        let was = unsafe { rsfpx_joint_set_id(self.raw, id) };
        if was != u32::MAX {
            self.own_id.get_or_insert(was);
        }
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

/// A revolute joint as Unity's PhysX holds it (`cpp/revolute.cpp`).
pub struct Revolute {
    /// As `D6::local`.
    pub local: [[f32; 7]; 2],
    /// Inverse mass scales of both bodies; the limit's restitution, bounceThreshold, contactDistance, upper and lower.
    pub values: [f32; 7],
    pub flags: u16,
    pub break_force: f32,
    pub break_torque: f32,
}

impl World {
    /// `r` from body `a` to body `b`.
    pub fn revolute_joint(&mut self, a: u32, b: u32, r: &Revolute) -> Option<Joint> {
        let local: Vec<f32> = r.local.concat();
        let j = unsafe { rsfpx_revolute_joint(self.0, a, b, local.as_ptr(), r.values.as_ptr(), u32::from(r.flags), r.break_force, r.break_torque) };
        (!j.is_null()).then_some(Joint { raw: j, own_id: None })
    }

    /// `d` from body `a` to body `b` (None: the world).
    pub fn d6_joint(&mut self, a: u32, b: Option<u32>, d: &D6) -> Option<Joint> {
        let j = unsafe {
            let local: Vec<f32> = d.local.concat();
            rsfpx_d6_joint(self.0, a, b.unwrap_or(u32::MAX), local.as_ptr(), d.data.as_ptr(), d.data.len() as u32, u32::from(d.flags), d.break_force, d.break_torque)
        };
        (!j.is_null()).then_some(Joint { raw: j, own_id: None })
    }
}

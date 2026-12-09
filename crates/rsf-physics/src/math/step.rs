//! `#[trace_locals]` bytes of the vector types: Unity's field order (Vector3 x,y,z; Quaternion
//! x,y,z,w), as vanilla's boxed-struct step logs them.

use rsf_vectors::step::StepVal;

use super::{Quat, Vec3};

impl StepVal for Vec3 {
    fn step_bytes(&self) -> Vec<u8> {
        [self.x, self.y, self.z].step_bytes()
    }
}

impl StepVal for Quat {
    fn step_bytes(&self) -> Vec<u8> {
        [self.x, self.y, self.z, self.w].step_bytes()
    }
}

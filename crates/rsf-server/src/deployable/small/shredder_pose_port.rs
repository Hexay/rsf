//! `LargeShredder.ServerUpdate`'s pose maths (LargeShredder.cs:214-229): the rail lerp and the
//! shredded entity's forced-up look plus Perlin sway. The method's tag and clock are
//! misc_port's `shredder_server_update`. Breadth pass: unwired; the caller reads the transforms and
//! writes the results back.

use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::perlin::perlin_noise;

use crate::math::{rot, unity};

/// The shredded entity's frame as `ServerUpdate` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShreddedFrame {
    /// `transform.TransformDirection(component.shredDirection)` and of `-shredDirection`.
    pub shred_dir: Vec3,
    pub shred_dir_neg: Vec3,
    /// `currentlyShredding.transform.forward`
    pub forward: Vec3,
    /// `component.transform.up`
    pub liftable_up: Vec3,
    /// The shredder's `transform.right`.
    pub shredder_right: Vec3,
    /// `entryRotation`
    pub entry_rotation: Quat,
}

/// `(shredRail.localPosition, shredRail.rotation)` at `t` / `t2`.
pub fn shred_rail_pose(start_pos: Vec3, end_pos: Vec3, start_rot: Vec3, end_rot: Vec3, t: f32, t2: f32) -> (Vec3, Quat) {
    (unity::lerp_v(start_pos, end_pos, t), rot::look_rotation(unity::lerp_v(start_rot, end_rot, t2), Vec3::UP))
}

/// `currentlyShredding.transform.rotation` at `Time.time`, `t2` along the rotation lerp.
pub fn shredded_rotation(f: &ShreddedFrame, time: f32, t2: f32, sway_speed: f32, sway_amount: f32) -> Quat {
    let mut vector = f.shred_dir;
    if unity::dot_v(-vector, f.forward) > unity::dot_v(vector, f.forward) {
        vector = f.shred_dir_neg;
    }
    let flag = unity::dot_v(f.liftable_up, Vec3::UP) >= -0.95;
    let mut b = rot::look_rotation_forced_up(vector, if flag { -f.shredder_right } else { f.shredder_right });
    let num2 = time * sway_speed;
    let num3 = perlin_noise(num2, 0.0);
    let num4 = perlin_noise(0.0, num2 + 150.0);
    b = unity::mul(b, unity::euler(v3(num3 * sway_amount, 0.0, num4 * sway_amount)));
    unity::lerp(f.entry_rotation, b, t2)
}

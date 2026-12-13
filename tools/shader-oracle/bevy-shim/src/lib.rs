//! Stand-in for the slice of Bevy that the rsf-game sources shader-oracle compiles in import:
//! glam's maths (Bevy's own) and a `Transform` with the same matrix.

pub mod math {
    /// bevy_math's `proj`: what `PerspectiveProjection::get_clip_from_view` calls.
    pub use glam::camera::rh::proj::directx as proj;
    pub use glam::{Mat3, Mat4, Quat, Vec3, Vec4};
}

pub mod prelude {
    pub use glam::{Mat4, Quat, Vec3, Vec4};

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Transform {
        pub translation: Vec3,
        pub rotation: Quat,
        pub scale: Vec3,
    }

    impl Transform {
        pub fn to_matrix(&self) -> Mat4 {
            Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
        }

        pub fn transform_point(&self, point: Vec3) -> Vec3 {
            self.rotation * (self.scale * point) + self.translation
        }
    }
}

//! Stand-in for the slice of Bevy that `rsf-game/src/material/ext.rs` imports.

pub mod math {
    #[derive(Debug, Clone, Copy, Default, PartialEq)]
    pub struct Vec4 {
        pub x: f32,
        pub y: f32,
        pub z: f32,
        pub w: f32,
    }

    impl Vec4 {
        pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
            Self { x, y, z, w }
        }

        pub const fn from_array([x, y, z, w]: [f32; 4]) -> Self {
            Self { x, y, z, w }
        }

        pub const fn to_array(self) -> [f32; 4] {
            [self.x, self.y, self.z, self.w]
        }
    }
}

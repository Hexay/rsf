//! `InputState` as `PlayerServerInput` reads it (after `Flip`: no swallowed buttons).

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputState {
    pub buttons: i32,
    pub previous: i32,
    /// `current.mouseDelta.x`
    pub mouse_dx: f32,
    /// `current.mouseDelta.y` (a helicopter's pitch).
    pub mouse_dy: f32,
}

impl InputState {
    pub fn is_down(&self, b: i32) -> bool {
        self.buttons & b == b
    }

    pub fn was_down(&self, b: i32) -> bool {
        self.previous & b == b
    }

    pub fn just_pressed(&self, b: i32) -> bool {
        self.is_down(b) && !self.was_down(b)
    }

    pub fn just_released(&self, b: i32) -> bool {
        !self.is_down(b) && self.was_down(b)
    }

    /// The steer every ground vehicle takes: mouse steering while FIRE_THIRD is held
    /// (`steer + mouseDelta.x * 0.1`), else LEFT −1 / RIGHT +1 / 0.
    pub fn steer(&self, steer: f32) -> f32 {
        if self.is_down(button::FIRE_THIRD) {
            (steer as f64 + self.mouse_dx as f64 * 0.1f32 as f64) as f32
        } else if self.is_down(button::LEFT) {
            -1.0
        } else if self.is_down(button::RIGHT) {
            1.0
        } else {
            0.0
        }
    }

    /// FORWARD 1, else BACKWARD −1, else 0.
    pub fn pedal(&self) -> f32 {
        if self.is_down(button::FORWARD) {
            1.0
        } else if self.is_down(button::BACKWARD) {
            -1.0
        } else {
            0.0
        }
    }

    /// A FORWARD or BACKWARD press: what starts an engine that is off.
    pub fn start_press(&self) -> bool {
        self.just_pressed(button::FORWARD) || self.just_pressed(button::BACKWARD)
    }
}

/// `BUTTON`
pub mod button {
    pub const FORWARD: i32 = 2;
    pub const BACKWARD: i32 = 4;
    pub const LEFT: i32 = 8;
    pub const RIGHT: i32 = 0x10;
    pub const JUMP: i32 = 0x20;
    pub const DUCK: i32 = 0x40;
    pub const SPRINT: i32 = 0x80;
    pub const USE: i32 = 0x100;
    pub const FIRE_PRIMARY: i32 = 0x400;
    pub const FIRE_SECONDARY: i32 = 0x800;
    pub const RELOAD: i32 = 0x2000;
    pub const FIRE_THIRD: i32 = 0x800_0000;
}

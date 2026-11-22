//! `InputState`: a player's current and previous `InputMessage` and swallowed buttons
//! (InputState.cs). Breadth pass: unwired. `current`/`previous` are allocated with the state and
//! never reassigned, so vanilla's null checks can't fire and are left out.

use crate::math::Vec3;

/// The `InputMessage` fields `InputState` copies.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputMessage {
    pub buttons: i32,
    pub aim_angles: Vec3,
    pub mouse_delta: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputState {
    pub current: InputMessage,
    pub previous: InputMessage,
    swallowed_buttons: i32,
}

impl InputState {
    /// port: InputState.IsDown
    #[crate::probe::hit]
    pub fn is_down(&self, btn: i32) -> bool {
        if (self.swallowed_buttons as u32 & btn as u32) == btn as u32 {
            return false;
        }
        (self.current.buttons as u32 & btn as u32) == btn as u32
    }

    /// port: InputState.WasDown
    #[crate::probe::hit]
    pub fn was_down(&self, btn: i32) -> bool {
        (self.previous.buttons as u32 & btn as u32) == btn as u32
    }

    /// port: InputState.IsAnyDown — `(float)(buttons & ~swallowed) > 0`: a negative mask reads as none.
    #[crate::probe::hit]
    pub fn is_any_down(&self) -> bool {
        (self.current.buttons & !self.swallowed_buttons) as f32 > 0.0
    }

    /// port: InputState.WasJustPressed
    #[crate::probe::hit]
    pub fn was_just_pressed(&self, btn: i32) -> bool {
        self.is_down(btn) && !self.was_down(btn)
    }

    /// port: InputState.WasJustReleased
    #[crate::probe::hit]
    pub fn was_just_released(&self, btn: i32) -> bool {
        !self.is_down(btn) && self.was_down(btn)
    }

    /// port: InputState.SwallowButton
    #[crate::probe::hit]
    pub fn swallow_button(&mut self, btn: i32) {
        self.swallowed_buttons |= btn;
    }

    /// port: InputState.AimAngle — `Quaternion.Euler(current.aimAngles)`.
    #[crate::probe::hit]
    pub fn aim_angle(&self) -> rsf_physics::Quat {
        let a = self.current.aim_angles;
        crate::math::unity::euler(rsf_physics::v3(a.x, a.y, a.z))
    }

    /// port: InputState.MouseDelta
    #[crate::probe::hit]
    pub fn mouse_delta(&self) -> Vec3 {
        self.current.mouse_delta
    }

    /// port: InputState.Flip — current moves to previous; swallowed buttons reset.
    #[crate::probe::hit]
    pub fn flip(&mut self, new_current: &InputMessage) {
        self.swallowed_buttons = 0;
        self.previous = self.current;
        self.current = *new_current;
    }

    /// port: InputState.Clear
    #[crate::probe::hit]
    pub fn clear(&mut self) {
        self.current.buttons = 0;
        self.previous.buttons = 0;
        self.set_mouse_delta(Vec3::default());
        self.swallowed_buttons = 0;
    }

    /// port: InputState.SetMouseDelta
    #[crate::probe::hit]
    pub fn set_mouse_delta(&mut self, d: Vec3) {
        self.previous.mouse_delta = d;
        self.current.mouse_delta = d;
    }
}

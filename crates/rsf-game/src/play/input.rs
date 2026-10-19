//! First-person bindings: 1-6 hold a belt slot, left mouse (held) swings, E picks up / opens.
//! Tab (`panel`) and ` (`console`) bind their own keys.

use super::act::{Act, Swing};
use crate::player::CameraMode;
use crate::player::input::Focus;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

const BELT_KEYS: [KeyCode; 6] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
];

/// Runs before `player::input::toggle_views_and_cursor`, so the click that grabs the cursor
/// doesn't also swing.
pub fn read_play_input(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mode: Res<CameraMode>,
    focus: Res<Focus>,
    cursor: Query<&CursorOptions, With<PrimaryWindow>>,
    mut act: Act,
) {
    act.forget_lost_item();
    if *mode == CameraMode::Fly || focus.typing || focus.panel {
        return;
    }
    if let Some(slot) = BELT_KEYS.iter().position(|k| keys.just_pressed(*k)) {
        let item = act.hold_slot(slot as i32);
        info!("belt slot {}: holding {item}", slot + 1);
    }
    if keys.just_pressed(KeyCode::KeyE)
        && let Some((id, u)) = act.use_it()
    {
        info!("{} {id}", u.verb());
    }
    let grabbed = cursor
        .single()
        .is_ok_and(|c| c.grab_mode != CursorGrabMode::None);
    if grabbed && buttons.pressed(MouseButton::Left) {
        match act.swing() {
            Swing::Hit(id) => info!("swing hit {id}"),
            Swing::Air => info!("swing"),
            Swing::Cooling | Swing::NoMelee => {}
        }
    }
}

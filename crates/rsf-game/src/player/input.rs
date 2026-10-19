//! Keyboard and mouse -> the local player's intent and view angles; F1 fly camera, F2 server
//! gizmo, click to grab the cursor, Esc to release it.

use super::{CameraMode, DebugView, LocalPlayer};
use bevy::camera_controller::free_camera::FreeCameraState;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

/// Degrees per pixel of mouse motion.
const MOUSE_SENSITIVITY: f32 = 0.12;
const MAX_PITCH: f32 = 89.0;

/// Set by the play UI (`crate::play`): a panel owns the cursor, a text line the keyboard.
#[derive(Resource, Default)]
pub struct Focus {
    pub panel: bool,
    pub typing: bool,
}

fn axis(keys: &ButtonInput<KeyCode>, neg: KeyCode, pos: KeyCode) -> f32 {
    f32::from(u8::from(keys.pressed(pos))) - f32::from(u8::from(keys.pressed(neg)))
}

/// WASD, Shift sprint, Ctrl crouch, Space jump and mouse look (while the cursor is grabbed).
/// In fly mode or while typing the player gets no input and stands still.
pub fn read_player_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<AccumulatedMouseMotion>,
    mode: Res<CameraMode>,
    focus: Res<Focus>,
    cursor: Query<&CursorOptions, With<PrimaryWindow>>,
    mut lp: ResMut<LocalPlayer>,
) {
    if *mode == CameraMode::Fly || focus.typing {
        lp.intent = super::movement::Intent {
            yaw: lp.yaw,
            ..default()
        };
        lp.jump_held = false;
        return;
    }
    let grabbed = cursor
        .single()
        .is_ok_and(|c| c.grab_mode != CursorGrabMode::None);
    if grabbed {
        lp.yaw = (lp.yaw + mouse.delta.x * MOUSE_SENSITIVITY).rem_euclid(360.0);
        lp.pitch = (lp.pitch + mouse.delta.y * MOUSE_SENSITIVITY).clamp(-MAX_PITCH, MAX_PITCH);
    }
    lp.intent.axes = [
        axis(&keys, KeyCode::KeyA, KeyCode::KeyD),
        axis(&keys, KeyCode::KeyS, KeyCode::KeyW),
    ];
    lp.intent.yaw = lp.yaw;
    lp.intent.sprint = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    lp.intent.crouch = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    lp.intent.jump |= keys.just_pressed(KeyCode::Space);
    lp.jump_held = keys.pressed(KeyCode::Space);
}

/// F1 switches first person / fly camera (the fly camera starts where the eyes are), F2 the
/// server gizmo; in first person a left click grabs the cursor and Esc releases it.
pub fn toggle_views_and_cursor(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    focus: Res<Focus>,
    mut mode: ResMut<CameraMode>,
    mut debug: ResMut<DebugView>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut camera: Query<(&Transform, &mut FreeCameraState), With<Camera3d>>,
) {
    if keys.just_pressed(KeyCode::F2) {
        debug.server_gizmo = !debug.server_gizmo;
    }
    if keys.just_pressed(KeyCode::F1) {
        *mode = match *mode {
            CameraMode::FirstPerson => CameraMode::Fly,
            CameraMode::Fly => CameraMode::FirstPerson,
        };
        info!("camera mode {:?}", *mode);
    }
    if let Ok((t, mut fly)) = camera.single_mut() {
        let want = *mode == CameraMode::Fly;
        if want && !fly.enabled {
            let (yaw, pitch, _) = t.rotation.to_euler(EulerRot::YXZ);
            fly.yaw = yaw;
            fly.pitch = pitch;
        }
        if fly.enabled != want {
            fly.enabled = want;
        }
    }
    if *mode == CameraMode::Fly || focus.panel || focus.typing {
        return;
    }
    let Ok(mut c) = cursor.single_mut() else {
        return;
    };
    if buttons.just_pressed(MouseButton::Left) && c.grab_mode == CursorGrabMode::None {
        c.grab_mode = CursorGrabMode::Locked;
        c.visible = false;
    }
    if keys.just_pressed(KeyCode::Escape) && c.grab_mode != CursorGrabMode::None {
        c.grab_mode = CursorGrabMode::None;
        c.visible = true;
    }
}

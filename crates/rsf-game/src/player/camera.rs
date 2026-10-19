//! First-person camera at the predicted eyes, and the F2 gizmo: our networked body (server
//! view) as a wire capsule, the predicted feet as a cross.

use super::{CameraMode, DebugView, LocalPlayer};
use crate::convert;
use crate::net::markers::{CAPSULE_CENTRE, CAPSULE_LENGTH, CAPSULE_RADIUS};
use crate::net::players::OwnPlayer;
use bevy::prelude::*;

fn bevy_point(p: rsf_physics::Vec3) -> Vec3 {
    Vec3::from_array(convert::position([p.x, p.y, p.z]))
}

pub fn place_first_person_camera(
    mode: Res<CameraMode>,
    lp: Res<LocalPlayer>,
    mut camera: Query<&mut Transform, With<Camera3d>>,
) {
    let (CameraMode::FirstPerson, Some(body)) = (*mode, lp.body) else {
        return;
    };
    let Ok(mut cam) = camera.single_mut() else {
        return;
    };
    cam.translation = bevy_point(body.feet) + Vec3::Y * lp.eye_height();
    cam.rotation = convert::euler_degrees([lp.pitch, lp.yaw, 0.0]);
}

pub fn draw_server_gizmo(
    debug: Res<DebugView>,
    lp: Res<LocalPlayer>,
    own: Query<&GlobalTransform, With<OwnPlayer>>,
    mut gizmos: Gizmos,
) {
    if !debug.server_gizmo {
        return;
    }
    let server = Color::srgb(1.0, 0.55, 0.1);
    for t in &own {
        let feet = t.translation();
        let half = CAPSULE_LENGTH * 0.5;
        let (low, high) = (
            feet + Vec3::Y * (CAPSULE_CENTRE - half),
            feet + Vec3::Y * (CAPSULE_CENTRE + half),
        );
        gizmos.sphere(Isometry3d::from_translation(low), CAPSULE_RADIUS, server);
        gizmos.sphere(Isometry3d::from_translation(high), CAPSULE_RADIUS, server);
        for dir in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let r = dir * CAPSULE_RADIUS;
            gizmos.line(low + r, high + r, server);
        }
    }
    if let Some(body) = lp.body {
        let feet = bevy_point(body.feet);
        gizmos.cross(
            Isometry3d::from_translation(feet),
            0.3,
            Color::srgb(0.2, 1.0, 0.3),
        );
    }
}

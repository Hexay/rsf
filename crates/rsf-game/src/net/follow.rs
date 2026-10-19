//! `--replay`: the camera rides the recorded player.

use super::entities::{EntityFeed, place};
use crate::view::View;
use bevy::prelude::*;
use rsf_client::movement::EYE_HEIGHT;

/// Keeps the camera on the recorded player until the stream first goes quiet (a replay's burst
/// may move it), then leaves it to the fly controls: first person at eye height facing its yaw,
/// or orbiting at `View::distance` with the view's yaw/pitch.
pub fn follow_own_player(
    mut feed: ResMut<EntityFeed>,
    view: Res<View>,
    mut camera: Query<&mut Transform, With<Camera3d>>,
) {
    if view.eye.is_some() || (feed.camera_placed && feed.quiet_frames > 2) {
        return;
    }
    let Some(own) = feed.own_entity().cloned() else {
        return;
    };
    let Ok(mut cam) = camera.single_mut() else {
        return;
    };
    let body = place(&own.pos, &own.rot);
    let eye = body.translation + Vec3::Y * EYE_HEIGHT;
    *cam = match view.distance {
        Some(d) => {
            let dir = Quat::from_euler(
                EulerRot::YXZ,
                view.yaw.to_radians(),
                view.pitch.to_radians(),
                0.0,
            ) * Vec3::NEG_Z;
            Transform::from_translation(eye + dir * d).looking_at(eye, Vec3::Y)
        }
        None => Transform::from_translation(eye).with_rotation(body.rotation),
    };
    feed.camera_placed = true;
    if feed.quiet_frames == 2 {
        let unresolved: usize = feed.unresolved.values().sum();
        info!(
            "camera on own player {} at {:?} after {} packets; {} entities, {} with unresolved \
             prefab ids {:?}",
            own.id,
            own.pos,
            feed.packets,
            feed.spawned_count(),
            unresolved,
            feed.unresolved
        );
    }
}

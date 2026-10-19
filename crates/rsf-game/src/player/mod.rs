//! The local player of a live join: input (or the autopilot) -> intent, local movement
//! prediction against rsf-physics (`movement`, `collide`), reconciliation with the server and
//! the pose the live session ticks out (`sync`), the first-person camera and the debug gizmo
//! (`camera`), and the tracking log (`track`).

mod camera;
mod collide;
pub mod input;
pub mod movement;
pub mod sync;
pub mod track;

#[cfg(test)]
mod antihack_tests;

use crate::net::entities::apply_entity_packets;
use crate::physics::Physics;
use bevy::prelude::*;
use movement::{Body, Intent, advance_body};
use std::path::PathBuf;

/// The predicted player (Unity space) and what drives it.
#[derive(Resource, Default)]
pub struct LocalPlayer {
    /// None until the server's player is awake and we have placed it.
    pub body: Option<Body>,
    /// Unity degrees; pitch positive looks down.
    pub yaw: f32,
    pub pitch: f32,
    pub intent: Intent,
    /// Jump held (the button), as opposed to `intent.jump` (just pressed).
    pub jump_held: bool,
    /// Server corrections applied to `body`.
    pub corrections_applied: u64,
}

impl LocalPlayer {
    pub fn eye_height(&self) -> f32 {
        let ducking = self.body.map_or(0.0, |b| b.ducking);
        rsf_client::movement::EYE_HEIGHT + rsf_client::movement::DUCK_EYE_OFFSET * ducking
    }
}

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CameraMode {
    #[default]
    FirstPerson,
    /// F1: free fly/debug camera; the player stands still and keeps ticking.
    Fly,
}

/// F2: draw our own networked position (the server's view of us).
#[derive(Resource, Default)]
pub struct DebugView {
    pub server_gizmo: bool,
}

pub struct PlayerPlugin {
    pub track_log: Option<PathBuf>,
}

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalPlayer>()
            .init_resource::<CameraMode>()
            .init_resource::<DebugView>()
            .init_resource::<input::Focus>()
            .insert_resource(track::Tracker::new(self.track_log.clone()))
            .add_systems(
                Update,
                (
                    input::read_player_input,
                    input::toggle_views_and_cursor,
                    sync::sync_with_server,
                    step_local_player,
                    sync::publish_pose,
                    camera::place_first_person_camera,
                    camera::draw_server_gizmo,
                    track::record_tracking,
                )
                    .chain()
                    .after(apply_entity_packets),
            );
    }
}

/// Advances the prediction by this frame's time.
fn step_local_player(
    time: Res<Time<Real>>,
    physics: Option<Res<Physics>>,
    mut lp: ResMut<LocalPlayer>,
) {
    let Some(physics) = physics else { return };
    let dt = time.delta_secs().min(0.25);
    let intent = lp.intent;
    if let Some(body) = lp.body.as_mut() {
        advance_body(&physics.world, body, &intent, dt);
    }
    lp.intent.jump = false;
}

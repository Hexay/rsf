//! Player entities: our own networked body is hidden (the camera is the local prediction) and
//! drawn as a gizmo on demand; the others move through `lerp`.

use bevy::prelude::*;

/// Our own player's networked entity (the server's view of us).
#[derive(Component)]
pub struct OwnPlayer;

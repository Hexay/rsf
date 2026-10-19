//! Where each player actually is and looks, from their own ticks (position and aim angles), so
//! the director can re-assert a scene's pose before capturing and record what was captured.

use bevy_ecs::prelude::*;
use fidelity::meta::{PlayerPose, Pose};
use fidelity::scenes::Scene;

use crate::entity::Transform;
use crate::entity::player::{Player, flags, life};

/// A player more than this far off the scene's view (degrees) or position (metres, horizontal)
/// gets the pose re-sent before the capture.
pub const MAX_VIEW_ERR_DEG: f32 = 1.5;
pub const MAX_POS_ERR_M: f32 = 0.75;

/// Awake, alive, connected players' poses (`viewAngles`: x pitch, y yaw).
pub fn player_poses(world: &mut World) -> Vec<PlayerPose> {
    let mut q = world.query::<(&Player, &Transform)>();
    q.iter(world)
        .filter(|(p, _)| p.lifestate == life::ALIVE && !p.has(flags::SLEEPING) && p.owner.is_some())
        .map(|(p, t)| PlayerPose {
            userid: p.userid,
            pose: Pose {
                pos: [t.position.x, t.position.y, t.position.z],
                yaw: p.view_angles.y,
                pitch: p.view_angles.x,
            },
        })
        .collect()
}

/// Players off the scene's pose: (userid, view error degrees, horizontal error metres).
pub fn off_pose(poses: &[PlayerPose], s: &Scene) -> Vec<(u64, f32, f32)> {
    let want = Pose {
        pos: s.pos,
        yaw: s.yaw,
        pitch: s.pitch,
    };
    poses
        .iter()
        .map(|p| {
            let (angle, metres) = p.pose.distance(&want);
            (p.userid, angle, metres)
        })
        .filter(|(_, a, m)| *a > MAX_VIEW_ERR_DEG || *m > MAX_POS_ERR_M)
        .collect()
}

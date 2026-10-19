//! Player entities: other players interpolate between network updates; our own networked body
//! is hidden (the camera is the local prediction) and drawn as a gizmo on demand.

use bevy::prelude::*;

/// Our own player's networked entity (the server's view of us).
#[derive(Component)]
pub struct OwnPlayer;

/// The latest networked pose of a player, with when it arrived (seconds of real time).
#[derive(Component, Clone, Copy)]
pub struct NetTarget {
    pub to: Transform,
    pub received: f32,
}

/// The segment being drawn: from the pose shown when the update arrived to the update.
#[derive(Component, Clone, Copy)]
pub struct NetInterp {
    from: Transform,
    to: Transform,
    start: f32,
    duration: f32,
    last_received: f32,
}

/// A segment lasts the measured interval between updates, within these bounds.
const MIN_BLEND: f32 = 1.0 / 32.0;
const MAX_BLEND: f32 = 0.25;

/// Starts a new segment for each changed target and advances every segment.
pub fn interpolate_players(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut players: Query<(
        Entity,
        Ref<NetTarget>,
        &mut Transform,
        Option<&mut NetInterp>,
    )>,
) {
    let now = time.elapsed_secs();
    for (e, target, mut shown, interp) in &mut players {
        let Some(mut i) = interp else {
            *shown = target.to;
            commands.entity(e).insert(NetInterp {
                from: target.to,
                to: target.to,
                start: now,
                duration: MIN_BLEND,
                last_received: target.received,
            });
            continue;
        };
        if target.is_changed() {
            i.duration = (target.received - i.last_received).clamp(MIN_BLEND, MAX_BLEND);
            i.from = *shown;
            i.to = target.to;
            i.start = now;
            i.last_received = target.received;
        }
        let a = ((now - i.start) / i.duration).clamp(0.0, 1.0);
        shown.translation = i.from.translation.lerp(i.to.translation, a);
        shown.rotation = i.from.rotation.slerp(i.to.rotation, a);
    }
}

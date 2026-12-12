//! Network entity poses: interpolated (vanilla's `PositionLerp`, `position`) for the entities
//! vanilla interpolates (`rule`), placed as received otherwise.
//! docs/archive/il2cpp/interpolation.md.

pub mod position;
pub mod rule;

use bevy::prelude::*;
use position::{LerpClock, LerpParams, PositionLerp};
use std::collections::HashMap;

/// `BaseEntity`'s re-enable of an idle lerp snaps it to the shown pose this far in the past (s).
const REENABLE_BACKDATE: f32 = 0.1;

/// One networked local pose, in arrival order.
pub struct PoseUpdate {
    pub entity: Entity,
    pub to: Transform,
    pub server_time: f32,
    /// The entity's parameters when vanilla would interpolate this update; None places it.
    pub lerp: Option<LerpParams>,
}

#[derive(Resource, Default)]
pub struct PoseUpdates(pub Vec<PoseUpdate>);

fn place(shown: &mut Transform, to: &Transform) {
    shown.translation = to.translation;
    shown.rotation = to.rotation;
}

/// port: BaseEntity.OnPositionUpdate — snapshot into the lerp (created on first use, re-enabled
/// after idling), or drop it and place the pose.
pub fn apply_poses(
    mut commands: Commands,
    mut updates: ResMut<PoseUpdates>,
    mut clock: ResMut<LerpClock>,
    time: Res<Time<Real>>,
    mut shown: Query<(&mut Transform, Option<&mut PositionLerp>)>,
) {
    let now = time.elapsed_secs();
    let mut created: HashMap<Entity, PositionLerp> = HashMap::new();
    for u in updates.0.drain(..) {
        let Ok((mut t, lerp)) = shown.get_mut(u.entity) else { continue };
        let Some(params) = u.lerp else {
            place(&mut t, &u.to);
            if lerp.is_some() {
                commands.entity(u.entity).remove::<PositionLerp>();
            }
            created.remove(&u.entity);
            continue;
        };
        let l = match lerp {
            Some(l) => l.into_inner(),
            None => created.entry(u.entity).or_insert_with(|| {
                place(&mut t, &u.to);
                PositionLerp::new(params)
            }),
        };
        l.params = params;
        if !l.enabled {
            l.snap_to(&mut clock, &t, u.server_time - REENABLE_BACKDATE, now);
            l.enabled = true;
        }
        l.snapshot(&mut clock, &u.to, u.server_time, now);
    }
    for (e, l) in created {
        commands.entity(e).insert(l);
    }
}

/// port: PositionLerp.Cycle — every enabled lerp writes the pose it shows this frame.
pub fn cycle_lerps(time: Res<Time<Real>>, mut lerps: Query<(&mut Transform, &mut PositionLerp)>) {
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    for (mut t, mut l) in &mut lerps {
        if !l.enabled {
            continue;
        }
        if let Some((pos, rot)) = l.cycle(&t, now, dt) {
            t.translation = pos;
            t.rotation = rot;
        }
    }
}

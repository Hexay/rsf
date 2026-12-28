//! `Socket_Free`'s snap to the directions its target gives (`IPlacementDirectionProvider`: a `BoatBuildingBlock`): a
//! sail, small engine or steering wheel stands along its hull, turned by the player's own yaw.

use rsf_physics::vanilla::dot_managed;
use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::unity::native::angle_axis;
use rsf_unity::unity::transform::{local, transform_direction};
use rsf_unity::unity::vec::project_on_plane;

use super::Cx;
use super::geom::{look_rotation, mul, normalized};
use super::socket_def::FreeDef;
use super::target::Target;

/// The snapped rotation; `None` when the socket places freely.
pub(super) fn rotation(cx: &Cx, f: &FreeDef, target: &Target) -> Option<Quat> {
    if !f.snap_to_target_provided_rotations || target.is_holding_shift {
        return None;
    }
    let on = target.entity.as_ref()?;
    let block = cx.world.resource::<crate::truth::Prefabs>().get(on.prefab_id)?.fields.base.boat_block?;
    let player = cx.world.get::<crate::entity::Transform>(target.player)?.position.into();
    let dirs: Vec<Vec3> = block.snap_directions.into_iter().flatten().collect();
    Some(target_snapped_rotation(on.rotation, player, target.position, target.rotation.y, &dirs))
}

/// port: Socket_Free.GetTargetSnappedRotation
#[crate::probe::hit]
fn target_snapped_rotation(on: Quat, player: Vec3, at: Vec3, yaw: f32, dirs: &[Vec3]) -> Quat {
    let up = transform_direction(&[local(Vec3::ZERO, on)], v3(0.0, 1.0, 0.0));
    let wanted = normalized(project_on_plane(at - player, up));
    mul(angle_axis(yaw, up), look_rotation(best_cardinal(wanted, on, up, dirs), up))
}

/// port: Socket_Free.SnapToBestTargetLocalCardinal — the direction most along `wanted`, either way round.
#[crate::probe::hit]
fn best_cardinal(wanted: Vec3, on: Quat, up: Vec3, dirs: &[Vec3]) -> Vec3 {
    let frame = [local(Vec3::ZERO, on)];
    let (mut most, mut along, mut best) = (-1.0f32, 0.0f32, transform_direction(&frame, v3(0.0, 0.0, 1.0)));
    for &d in dirs {
        let flat = project_on_plane(transform_direction(&frame, d), up);
        if dot_managed(flat, flat) < 0.0001 {
            continue;
        }
        let flat = normalized(flat);
        let dot = dot_managed(wanted, flat);
        if dot.abs() > most {
            (most, along, best) = (dot.abs(), dot, flat);
        }
    }
    if along >= 0.0 { best } else { -best }
}

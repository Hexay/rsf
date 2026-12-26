//! `SocketMod_Attraction`: a placement's end pulled onto a neighbour's `AttractionPoint` of the same group.

use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value as Json;

use super::Cx;
use super::geom::{distance, euler, euler_angles, inverse, look_rotation, magnitude, mul, rot, trs_point};
use super::json::{bool_of, f32_of, str_of};
use super::target::Placement;
use super::vis;
use crate::entity::{Networkable, bounds};
use crate::math::{mathf, unity};
use crate::truth::Prefabs;

const POST_SNAP_ROTATIONS: [f32; 4] = [0.0, 90.0, 180.0, 270.0];

#[derive(Debug, Clone, PartialEq)]
pub struct Attraction {
    pub outer_radius: f32,
    pub inner_radius: f32,
    pub group_name: String,
    pub lock_rotation: bool,
    pub bypass_player_rotation: bool,
    pub ignore_rotation_for_radius_check: bool,
    pub shift_disable_snap: bool,
    pub shift_enable_snap: bool,
    pub apply_post_rotation_snapping: bool,
}

impl Attraction {
    pub(super) fn from_fields(f: &Json) -> Self {
        Self {
            outer_radius: f32_of(f, "outerRadius"),
            inner_radius: f32_of(f, "innerRadius"),
            group_name: str_of(f, "groupName"),
            lock_rotation: bool_of(f, "lockRotation"),
            bypass_player_rotation: bool_of(f, "bypassPlayerRotation"),
            ignore_rotation_for_radius_check: bool_of(f, "ignoreRotationForRadiusCheck"),
            shift_disable_snap: bool_of(f, "shiftDisableSnap"),
            shift_enable_snap: bool_of(f, "shiftEnableSnap"),
            apply_post_rotation_snapping: bool_of(f, "applyPostRotationSnapping"),
        }
    }

    /// port: SocketMod_Attraction.ModifyPlacement — `world_position` is the mod's.
    #[crate::probe::hit]
    pub(super) fn modify_placement(&self, cx: &Cx, world_position: Vec3, place: &mut Placement) {
        if (self.shift_enable_snap && !place.is_holding_shift) || (self.shift_disable_snap && place.is_holding_shift) {
            return;
        }
        let prefabs = cx.world.resource::<Prefabs>();
        let mut end = place.position + rot(place.rotation, world_position);
        let (start, start_rotation) = (place.position, place.rotation);
        let mut nearest: Option<(f32, Vec3, Quat)> = None;
        for e in vis::entities(cx.world, cx.phys, end, self.outer_radius * 2.0, -1) {
            if place.should_ignore(e) {
                continue;
            }
            let (Some(n), Some(pos)) = (cx.world.get::<Networkable>(e), bounds::position(cx.world, e)) else { continue };
            let q = bounds::rotation_of(cx.world, e);
            let points = prefabs.attributes.find(n.prefab_id, "AttractionPoint");
            for point in points.iter().filter(|p| p.fields["groupName"].as_str() == Some(self.group_name.as_str())) {
                let to = pos + rot(q, point.world_position);
                let away = magnitude(to - end);
                if self.ignore_rotation_for_radius_check {
                    let across = trs_point(pos, q, unity::lerp_unclamped_v(Vec3::ZERO, v3(point.world_position.x, 0.0, point.world_position.z), 2.0));
                    let d = distance(across, start);
                    if d < nearest.map_or(f32::MAX, |b| b.0) {
                        nearest = Some((d, across, q));
                    }
                }
                if away > self.outer_radius {
                    continue;
                }
                let pull = if self.lock_rotation { 1.0 } else { mathf::inverse_lerp(self.outer_radius, self.inner_radius, away) };
                place.rotation = if !self.lock_rotation {
                    let up = v3(0.0, 1.0, 0.0);
                    let aligned = mul(look_rotation(to - place.position, up), inverse(look_rotation(world_position, up)));
                    unity::lerp(place.rotation, aligned, pull)
                } else if self.bypass_player_rotation {
                    mul(q, point.local_rotation)
                } else {
                    let a = euler_angles(place.rotation);
                    euler(a - v3(a.x % 90.0, a.y % 90.0, a.z % 90.0) + euler_angles(q))
                };
                end = place.position + rot(place.rotation, world_position);
                place.position = place.position + (to - end) * pull;
            }
        }
        if let Some((_, position, rotation)) = nearest {
            (place.position, place.rotation) = (position, rotation);
        }
        if self.apply_post_rotation_snapping {
            place.rotation = post_snapped(place.rotation, start_rotation);
        }
    }
}

/// The quarter turn of `q` closest to `wanted`.
fn post_snapped(q: Quat, wanted: Quat) -> Quat {
    let mut best = (f32::MAX, q);
    for y in POST_SNAP_ROTATIONS {
        let turned = mul(q, euler(v3(0.0, y, 0.0)));
        let off = unity::angle(turned, wanted);
        if off < best.0 {
            best = (off, turned);
        }
    }
    best.1
}

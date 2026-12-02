//! `PreventBuildingMonumentTag.GetAttachedMonument` over the dumped tags and monuments
//! (`truth::world_bounds::MonumentTags`; indices into its `monuments`).
// TODO: unreached — the autoFindMonument tags sit on underwater-lab modules, whose prevent volumes
// physics doesn't place; the baked tags carry their monument's name already (`DeployHit::PreventBuilding`).

use rsf_physics::Vec3;
use rsf_unity::unity::vec::distance_2d;

use crate::truth::world_bounds::MonumentTag;

/// port: TerrainPath.FindClosest — the nearest live entry by `Vector3Ex.Distance2D`; a tie keeps
/// the earlier one.
#[crate::probe::hit]
pub fn find_closest(list: &[Option<Vec3>], pos: Vec3) -> Option<usize> {
    let mut result = None;
    let mut best = f32::MAX;
    for (i, item) in list.iter().enumerate() {
        let Some(p) = item else { continue };
        let d = distance_2d(*p, pos);
        // gotcha: vanilla's `!(d >= best)` — a NaN on either side takes the entry
        if d < best || d.is_nan() || best.is_nan() {
            result = Some(i);
            best = d;
        }
    }
    result
}

/// port: PreventBuildingMonumentTag.GetAttachedMonument — an `autoFindMonument` tag without one
/// attaches the closest of `TerrainMeta.Path.Monuments` (cached on the tag).
#[crate::probe::hit]
pub fn get_attached_monument(tag: &mut MonumentTag, monuments: &[Option<Vec3>]) -> Option<usize> {
    if tag.auto_find_monument && tag.attached.is_none() {
        tag.attached = find_closest(monuments, tag.position);
    }
    tag.attached
}

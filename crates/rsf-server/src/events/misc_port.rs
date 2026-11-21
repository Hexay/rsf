//! Small event callees: SupplyDrop's parachute flag, WorldSplineData's ends, the full
//! TransformUtil.GetGroundInfo, HitInfo.InitiatorPlayer, Vis.Buffer(OBB). Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Hit, Owner, QueryFilter, Vec3 as PVec3, v3};

use crate::base::flags::RESERVED3;
use crate::combat::hit::HitInfo;
use crate::entity::{NetIndex, NetId};
use crate::truth::trains::SplineData;

/// port: SupplyDrop.OnFlagsChanged — the base's, then `ParachuteRoot.SetActive(Reserved3)`;
/// returns the parachute's active state (`None` without a ParachuteRoot).
#[crate::probe::hit]
pub fn supply_drop_on_flags_changed(world: &mut World, e: Entity, old: i32, next: i32, has_parachute_root: bool) -> Option<bool> {
    crate::entity::flags_port::on_flags_changed(world, e, old, next);
    has_parachute_root.then_some(next & RESERVED3 == RESERVED3)
}

/// port: WorldSplineData.GetStartPoint — `inputPoints[0]`.
#[crate::probe::hit]
pub fn spline_start_point(d: &SplineData) -> PVec3 {
    d.start
}

/// port: WorldSplineData.GetEndPoint — `inputPoints[maxPointsIndex]`.
#[crate::probe::hit]
pub fn spline_end_point(d: &SplineData) -> PVec3 {
    d.end
}

/// port: WorldSplineData.GetStartTangent — `inputTangents[0]`.
#[crate::probe::hit]
pub fn spline_start_tangent(d: &SplineData) -> PVec3 {
    d.start_tangent
}

/// port: WorldSplineData.GetEndTangent — `inputTangents[maxPointsIndex]`.
#[crate::probe::hit]
pub fn spline_end_tangent(d: &SplineData) -> PVec3 {
    d.end_tangent
}

fn is_self_or_child_of(world: &World, owner: Owner, ignore: Entity) -> bool {
    let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(owner)) else { return false };
    let mut at = Some(e);
    while let Some(x) = at {
        if x == ignore {
            return true;
        }
        at = crate::children::parent_of(world, x).filter(|&p| p != x);
    }
    false
}

/// port: TransformUtil.GetGroundInfo(Vector3,Vector3&,Vector3&,Single,LayerMask,Transform) —
/// `(found, pos, normal)`: the first TraceAll hit not on `ignore` (or under it).
#[crate::probe::hit]
pub fn get_ground_info(world: &World, mut start_pos: PVec3, mut range: f32, mask: i32, ignore: Option<Entity>) -> (bool, PVec3, PVec3) {
    start_pos.y += 0.25;
    range += 0.25;
    let mut hits: Vec<Hit> = Vec::new();
    crate::physics::game_port::trace_all(world, start_pos, v3(0.0, -1.0, 0.0), 0.0, range, mask, None, &mut hits);
    for item in &hits {
        // TODO(exact): a hit on a static collider has no transform to compare (owner 0)
        if let Some(i) = ignore
            && item.owner != 0
            && is_self_or_child_of(world, item.owner, i)
        {
            continue;
        }
        return (true, item.point, item.normal);
    }
    (false, start_pos, v3(0.0, 1.0, 0.0))
}

/// `TerrainRendererBackend`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainRendererBackend {
    Unity,
    GeoClipmapping,
    Other,
}

/// port: TerrainRenderer.get_HasTerrain — `terrain` / `geo_clip_terrain`: those objects are set.
#[crate::probe::hit]
pub fn terrain_renderer_has_terrain(backend: TerrainRendererBackend, terrain: bool, geo_clip_terrain: bool) -> bool {
    if backend != TerrainRendererBackend::Unity || !terrain {
        if backend == TerrainRendererBackend::GeoClipmapping {
            return geo_clip_terrain;
        }
        return false;
    }
    true
}

/// port: HitInfo.get_InitiatorPlayer — `Initiator.ToPlayer()`.
#[crate::probe::hit]
pub fn initiator_player(world: &World, info: &HitInfo) -> Option<Entity> {
    crate::entity::hierarchy_port::to_player(world, info.initiator?)
}

/// port: Vis.Buffer(OBB,Int32,QueryTriggerInteraction) — the overlapping colliders' owners
/// (`colBuffer[..colCount]`).
#[crate::probe::hit]
pub fn vis_buffer_obb(world: &World, bounds: &Obb, layer_mask: i32) -> Vec<Owner> {
    // TODO(exact): GamePhysics.HandleIgnoreCollision's mask, colBuffer's 8192 cap and overlap order
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return Vec::new() };
    phys.world.overlap_owners(&crate::building::geom::obb_volume(bounds), &QueryFilter::mask(layer_mask))
}

//! What placement reads of a boat building station: its netting (`Socket_BoatBuildingNetting`, the netting
//! mods), its build area (`DeployVolumeRequireBoatBuildingVolume`) and the boat blocks already in it.

use bevy_ecs::entity::Entity;
use rsf_physics::layers::mask;
use rsf_physics::{QueryFilter, Vec3, Volume, v3};

use super::Cx;
use super::errors::{self, Phrase};
use super::socket_def::SocketModDef;
use super::socket_mod_overlap::{at, fail};
use super::target::Placement;
use super::vis;
use crate::deployable::boat_station;
use crate::truth::Prefabs;

/// `Layers.Mask.Trigger`.
const TRIGGER: i32 = 262_144;
/// The `Vis.Components` radius of the area lookups.
const AREA_RADIUS: f32 = 3.0;
/// `Layers.Mask.Deployed`.
const DEPLOYED: i32 = 256;

/// A boat-building `SocketMod` with the fields its check reads.
#[derive(Debug, Clone, PartialEq)]
pub enum BoatMod {
    Block { radius: f32, layer_mask: i32, wants_collide: bool, require_hull: bool, require_no_parent_boat: bool },
    BlockHeight { radius: f32, layer_mask: i32, triggers: bool, wants_collide: bool, max_height: f32 },
    /// `None`: the bake does not name the limited prefab.
    EntityLimit { limited: Option<u32>, limit: i32 },
    Netting { radius: f32, layer_mask: i32, wants_collide: bool },
    NettingPoint,
}

impl BoatMod {
    pub fn check(&self, cx: &Cx, m: &SocketModDef, place: &Placement) -> bool {
        let p = at(m, place);
        match *self {
            BoatMod::Block { radius, layer_mask, wants_collide, require_hull, require_no_parent_boat } => {
                let (contained, reason) = block_contained(cx, p, radius, layer_mask, require_hull, require_no_parent_boat);
                let error = if contained && !wants_collide { errors::CANNOT_PLACE_ON_BOAT } else { reason };
                contained == wants_collide || fail(cx, m, error)
            }
            BoatMod::BlockHeight { radius, layer_mask, triggers, wants_collide, max_height } => {
                let too_high = !valid_placement_height(cx, p, radius, layer_mask, triggers, max_height);
                too_high == wants_collide || fail(cx, m, errors::MUST_PLACE_ON_CONSTRUCTION)
            }
            BoatMod::EntityLimit { limited, limit } => is_below_limit(cx, p, limited, limit) || fail(cx, m, errors::BOAT_ENTITY_LIMIT),
            BoatMod::Netting { radius, layer_mask, wants_collide } => {
                let error = if wants_collide { errors::MUST_PLACE_ON_NETTING } else { errors::CANT_PLACE_ON_NETTING };
                netting_contained(cx, p, radius, layer_mask) == wants_collide || fail(cx, m, error)
            }
            BoatMod::NettingPoint => is_on_netting(cx, p) || fail(cx, m, errors::MUST_PLACE_ON_NETTING),
        }
    }
}

/// port: SocketMod_BoatBuildingBlock.Contained
#[crate::probe::hit]
fn block_contained(cx: &Cx, p: Vec3, radius: f32, layer_mask: i32, require_hull: bool, require_no_parent_boat: bool) -> (bool, Phrase) {
    let mut reason = errors::MUST_PLACE_ON_BOAT;
    for e in vis::entities(cx.world, cx.phys, p, radius, layer_mask) {
        let Some(hull) = boat_block_hull(cx, e) else { continue };
        if require_hull && !hull {
            reason = errors::REQUIRES_HULL;
        } else if !require_no_parent_boat || !on_player_boat(cx, e) {
            return (true, reason);
        }
    }
    (false, reason)
}

/// `BoatBuildingBlock.Hull`; `None` for any other entity.
fn boat_block_hull(cx: &Cx, e: Entity) -> Option<bool> {
    let id = cx.world.get::<crate::entity::Networkable>(e)?.prefab_id;
    Some(cx.world.resource::<Prefabs>().get(id)?.fields.base.boat_block.as_ref()?.hull)
}

fn on_player_boat(cx: &Cx, e: Entity) -> bool {
    crate::entity::networkable_port::get_parent_entity(cx.world, e).is_some_and(|p| crate::deployable::ctx::is(cx.world, p, "PlayerBoat"))
}

/// port: SocketMod_BoatBuildingBlockHeight.ValidPlacementHeight — `Env.oceanlevel` is 0.
#[crate::probe::hit]
fn valid_placement_height(cx: &Cx, p: Vec3, radius: f32, layer_mask: i32, triggers: bool, max_height: f32) -> bool {
    let filter = QueryFilter::mask(cx.phys.game().handle_ignore_collision(p, layer_mask));
    let filter = if triggers { filter.with_triggers() } else { filter };
    let block = overlapping(cx, p, radius, &filter).into_iter().any(|e| boat_block_hull(cx, e).is_some());
    !block || p.y <= max_height
}

/// The sphere's entities, each once, triggers included when `filter` has them.
fn overlapping(cx: &Cx, center: Vec3, radius: f32, filter: &QueryFilter) -> Vec<Entity> {
    let mut refs = Vec::new();
    cx.phys.world.overlap(&Volume::Sphere { center, radius }, filter, &mut refs);
    let mut out = Vec::new();
    for e in refs.into_iter().filter_map(|c| vis::entity_of(cx.world, cx.phys.world.describe(c)?.1)) {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// The stations whose build area trigger is within `radius` (`Vis.Components<TriggerBoatBuildingArea>`).
pub fn stations_near(cx: &Cx, p: Vec3, radius: f32) -> Vec<Entity> {
    let filter = QueryFilter::mask(TRIGGER).with_triggers();
    // The station's other triggers on the layer are filtered by the area itself.
    overlapping(cx, p, radius, &filter)
        .into_iter()
        .filter(|&e| boat_station::is_station(cx.world, e))
        .filter(|&e| boat_station::build_area_obb(cx.world, e, 0.0).is_some_and(|b| b.distance(p) <= radius))
        .collect()
}

/// port: SocketMod_BoatBuildingEntityLimit.IsBelowLimit
#[crate::probe::hit]
fn is_below_limit(cx: &Cx, p: Vec3, limited: Option<u32>, limit: i32) -> bool {
    let prefabs = cx.world.resource::<Prefabs>();
    let stations = stations_near(cx, p, AREA_RADIUS);
    let Some(class) = limited.and_then(|id| prefabs.get(id)).map(|i| i.type_name.clone()) else {
        // TODO(exact): needs the bake's `LimitedEntityTypePrefab`; without it nothing passes in an area.
        return stations.is_empty();
    };
    let same = |e: &Entity| crate::deployable::ctx::prefab(cx.world, *e).is_some_and(|i| i.type_name == class);
    let count = stations.iter().flat_map(|&s| boat_station::entities_in_build_area(cx.world, s, DEPLOYED, 0.0)).filter(same).count();
    // `Limit` is only reached by counting one.
    count == 0 || i32::try_from(count).is_ok_and(|n| n < limit)
}

/// port: SocketMod_BoatBuildingNetting.GetContained
#[crate::probe::hit]
fn netting_contained(cx: &Cx, p: Vec3, radius: f32, layer_mask: i32) -> bool {
    let hits = vis::buffer(cx.phys, p, radius, layer_mask);
    hits.into_iter().any(|h| is_netting(cx, h.owner, h.layer))
}

/// port: SocketMod_BoatBuildingNettingPoint.IsOnBoatBuildingNetting
#[crate::probe::hit]
fn is_on_netting(cx: &Cx, p: Vec3) -> bool {
    let mut hits = Vec::new();
    cx.game().trace_all_unordered(p + v3(0.0, 3.0, 0.0), v3(0.0, -1.0, 0.0), 0.0, 3.0, mask::TERRAIN, None, &mut hits);
    hits.into_iter().any(|h| is_netting(cx, h.owner, h.layer))
}

/// A station's only collider on the Terrain layer is its netting (truth fieldposes `Netting`).
fn is_netting(cx: &Cx, owner: u64, layer: u8) -> bool {
    1i32 << layer == mask::TERRAIN && vis::entity_of(cx.world, owner).is_some_and(|e| boat_station::is_station(cx.world, e))
}

/// port: DeployVolumeRequireBoatBuildingVolume.Check(Vector3,Quaternion,int) — blocked outside every station's area, or with a
/// point out of the first one found.
#[crate::probe::hit]
pub fn outside_build_area(cx: &Cx, points: &[Vec3], position: Vec3, rotation: rsf_physics::Quat) -> bool {
    let area = stations_near(cx, position, AREA_RADIUS).first().and_then(|&s| boat_station::build_area_obb(cx.world, s, 0.0));
    area.is_none_or(|a| points.iter().any(|&p| !a.contains(position + super::geom::rot(rotation, p))))
}

//! `TerrainMeta`'s bounds helpers (TerrainMeta.cs:87-99, 195-307, 386-412) over a procedural
//! map's terrain: `Position = (-size/2, TERRAIN_Y, -size/2)`, `Size = (size, TERRAIN_HEIGHT,
//! size)`. Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::WorldInfo;
use super::height::{TERRAIN_HEIGHT, TERRAIN_Y};

/// `TutorialIsland.TutorialBoundsSize`.
pub const TUTORIAL_BOUNDS_SIZE: f32 = 400.0;

/// `TerrainMeta.Position` / `Size` / `OneOverSize`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainMeta {
    pub position: PVec3,
    pub size: PVec3,
    pub one_over_size: PVec3,
}

impl TerrainMeta {
    /// TerrainMeta.Init: `Size = terrainData.size`, `OneOverSize = Size.Inverse()`.
    pub fn new(world_size: f32) -> Self {
        let size = v3(world_size, TERRAIN_HEIGHT, world_size);
        let position = v3(-0.5 * world_size, TERRAIN_Y, -0.5 * world_size);
        Self { position, size, one_over_size: v3(1.0 / size.x, 1.0 / size.y, 1.0 / size.z) }
    }

    pub fn of(world: &World) -> Option<Self> {
        world.get_resource::<WorldInfo>().map(|w| Self::new(w.size as f32))
    }
}

/// port: TerrainMeta.get_Position
#[crate::probe::hit]
pub fn position(t: &TerrainMeta) -> PVec3 {
    t.position
}

/// port: TerrainMeta.get_Size
#[crate::probe::hit]
pub fn size(t: &TerrainMeta) -> PVec3 {
    t.size
}

/// port: TerrainMeta.get_OneOverSize
#[crate::probe::hit]
pub fn one_over_size(t: &TerrainMeta) -> PVec3 {
    t.one_over_size
}

/// port: TerrainMeta.get_Center — `Position + Size * 0.5`.
#[crate::probe::hit]
pub fn center(t: &TerrainMeta) -> PVec3 {
    t.position + t.size * 0.5
}

/// port: TerrainMeta.NormalizeZ — Mono evaluates in double (as `world::height`'s NormalizeX).
#[crate::probe::hit]
pub fn normalize_z(t: &TerrainMeta, z: f32) -> f32 {
    ((f64::from(z) - f64::from(t.position.z)) * f64::from(t.one_over_size.z)) as f32
}

/// port: TerrainMeta.OutOfBounds — outside the terrain square.
#[crate::probe::hit]
pub fn out_of_bounds(t: &TerrainMeta, p: PVec3) -> bool {
    p.x < t.position.x || p.z < t.position.z || p.x > t.position.x + t.size.x || p.z > t.position.z + t.size.z
}

/// port: TerrainMeta.OutOfMargin — more than one world size past an edge.
#[crate::probe::hit]
pub fn out_of_margin(t: &TerrainMeta, p: PVec3) -> bool {
    p.x < t.position.x - t.size.x
        || p.z < t.position.z - t.size.z
        || p.x > t.position.x + t.size.x + t.size.x
        || p.z > t.position.z + t.size.z + t.size.z
}

/// port: TerrainMeta.OutOfMarginPlusTutorialBounds — the margin widened by the tutorial bounds.
#[crate::probe::hit]
pub fn out_of_margin_plus_tutorial_bounds(t: &TerrainMeta, p: PVec3) -> bool {
    let b = TUTORIAL_BOUNDS_SIZE;
    p.x < t.position.x - t.size.x - b
        || p.z < t.position.z - t.size.z - b
        || p.x > t.position.x + t.size.x + t.size.x + b
        || p.z > t.position.z + t.size.z + t.size.z + b
}

/// port: TerrainMeta.InnerDistToEdge2D — XZ distance to the nearest margin edge.
#[crate::probe::hit]
pub fn inner_dist_to_edge_2d(t: &TerrainMeta, p: PVec3) -> f32 {
    let x0 = t.position.x - t.size.x;
    let x1 = t.position.x + t.size.x + t.size.x;
    let z0 = t.position.z - t.size.z;
    let z1 = t.position.z + t.size.z + t.size.z;
    let (a, a2, a3, b) = ((p.x - x0).abs(), (p.x - x1).abs(), (p.z - z0).abs(), (p.z - z1).abs());
    a.min(a2.min(a3.min(b)))
}

/// port: ValidBounds.GetMaximumPointTutorial — TODO(exact): `worldBounds.extents.x` is a scene
/// value ours lacks; the terrain side of the `Min` is used.
#[crate::probe::hit]
pub fn maximum_point_tutorial(t: &TerrainMeta) -> f32 {
    t.position.x + t.size.x * 2.0 + TUTORIAL_BOUNDS_SIZE
}

/// port: TerrainMeta.IsPointWithinTutorialBounds — outside the inner square of the tutorial ring.
#[crate::probe::hit]
pub fn is_point_within_tutorial_bounds(t: &TerrainMeta, p: PVec3) -> bool {
    let m = maximum_point_tutorial(t);
    let lo = 0.0 - m + TUTORIAL_BOUNDS_SIZE;
    let hi = m - TUTORIAL_BOUNDS_SIZE;
    // gotcha: NaN-aware as vanilla's `!(a < b)`: a NaN coordinate is never outside
    let ge = |a: f32, b: f32| a.partial_cmp(&b) != Some(std::cmp::Ordering::Less);
    let le = |a: f32, b: f32| a.partial_cmp(&b) != Some(std::cmp::Ordering::Greater);
    if ge(p.x, lo) && le(p.x, hi) && ge(p.z, lo) {
        return p.z > hi;
    }
    true
}

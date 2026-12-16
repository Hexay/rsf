//! `TerrainMeta`'s bounds helpers (TerrainMeta.cs:87-99, 195-307, 386-412) over a procedural
//! map's terrain: `Position = (-size/2, TERRAIN_Y, -size/2)`, `Size = (size, TERRAIN_HEIGHT,
//! size)`. Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::WorldInfo;
use super::height::{TERRAIN_HEIGHT, TERRAIN_Y};
use crate::vector::{Cx, FromProbe, Json, Vector};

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

/// The bench's world, once the vector's recorded `TerrainMeta` statics have sized it.
impl FromProbe for TerrainMeta {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        if !cx.v.pre.s.keys().any(|k| k.starts_with("TerrainMeta.<")) {
            return Err(rsf_vectors::reason::unrecorded("TerrainMeta.Size"));
        }
        Self::of(cx.world).ok_or_else(|| "no WorldInfo".into())
    }
}

/// `HeightMap::normalize` on a map of the recorded size (`TerrainMeta.NormalizeX`).
pub fn normalize_x(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let mut cx = Cx::new(world, v);
    let (meta, x) = (TerrainMeta::from_probe(&mut cx, "t")?, f32::from_probe(&mut cx, "x")?);
    // as-ok: TerrainMeta::of's size is WorldInfo's u32
    let map = super::HeightMap::new(meta.size.x as u32, 2, vec![0; 4]).ok_or("no HeightMap")?;
    Ok(Some(crate::probe::V::from(map.normalize(x)).json()))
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
    ((f64::from(z) - f64::from(position(t).z)) * f64::from(one_over_size(t).z)) as f32
}

/// port: TerrainMeta.OutOfBounds — outside the terrain square.
#[crate::probe::hit]
pub fn out_of_bounds(t: &TerrainMeta, p: PVec3) -> bool {
    p.x < t.position.x || p.z < t.position.z || p.x > t.position.x + t.size.x || p.z > t.position.z + t.size.z
}

/// port: TerrainMeta.OutOfMargin — more than one world size past an edge.
#[crate::probe::hit]
pub fn out_of_margin(t: &TerrainMeta, p: PVec3) -> bool {
    let (pos, size) = (position(t), size(t));
    p.x < pos.x - size.x || p.z < pos.z - size.z || p.x > pos.x + size.x + size.x || p.z > pos.z + size.z + size.z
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
/// inlines: TerrainMeta.get_Position, TerrainMeta.get_Size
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

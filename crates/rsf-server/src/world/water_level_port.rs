//! `WaterLevel.GetWaterInfo` and its info-derived queries (WaterLevel.cs:14-310, 571-610, 837-916),
//! plus `BaseEntity.WaterTestFromVolumes`. Breadth pass: unwired. The engine lookups (water/terrain
//! height, `WaterVolume` overlaps, `WaterSystem.Collision.GetIgnore`) are [`WaterQueries`].

use rsf_physics::vanilla::Bounds;
use rsf_physics::{Vec3, v3};

use crate::math::{mathf, unity};

/// `WaterLevel.InvalidWaterHeight`.
pub const INVALID_WATER_HEIGHT: f32 = -1000.0;

/// `WaterLevel.WaterInfo`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaterInfo {
    pub is_valid: bool,
    pub current_depth: f32,
    pub overall_depth: f32,
    pub surface_level: f32,
    pub terrain_height: f32,
    pub artifical_water: bool,
    pub topology: i32,
}

/// The engine lookups `GetWaterInfo` makes; `for_entity` is the `forEntity` argument's id.
pub trait WaterQueries {
    /// `WaterLevel.GetWaterLevel(pos, waves)`.
    fn water_level(&self, pos: Vec3, waves: bool) -> f32;
    /// `TerrainMeta.HeightMap.GetHeight(pos)`; `None` without a (initialized) heightmap.
    fn terrain_height(&self, pos: Vec3) -> Option<f32>;
    /// `GetWaterInfoFromVolumes(pos, forEntity)`.
    fn volumes_at(&self, pos: Vec3, for_entity: Option<u64>) -> WaterInfo;
    /// `GetWaterInfoFromVolumes(bounds, forEntity)`.
    fn volumes_in(&self, bounds: &Bounds, for_entity: Option<u64>) -> WaterInfo;
    /// `GetWaterInfoFromVolumes(start, end, radius, forEntity)`.
    fn volumes_along(&self, start: Vec3, end: Vec3, radius: f32, for_entity: Option<u64>) -> WaterInfo;
    /// `WaterSystem.Collision && WaterSystem.Collision.GetIgnore(pos)`.
    fn ignore_at(&self, pos: Vec3) -> bool;
    /// `… GetIgnore(bounds)`.
    fn ignore_in(&self, bounds: &Bounds) -> bool;
    /// `… GetIgnore(start, end, radius)`.
    fn ignore_along(&self, start: Vec3, end: Vec3, radius: f32) -> bool;
}

fn min_y(b: &Bounds) -> f32 {
    b.center.y - b.extents.y
}

fn max_y(b: &Bounds) -> f32 {
    b.center.y + b.extents.y
}

/// port: WaterLevel.WaterInfo.ApproxEquals
#[crate::probe::hit]
pub fn approx_equals(left: &WaterInfo, right: &WaterInfo, epsilon: f32) -> bool {
    let num = left.current_depth - right.current_depth;
    let num2 = left.overall_depth - right.overall_depth;
    let num3 = left.surface_level - right.surface_level;
    let num4 = left.terrain_height - right.terrain_height;
    let num5 = epsilon * epsilon;
    left.is_valid == right.is_valid
        && num * num < num5
        && num2 * num2 < num5
        && num3 * num3 < num5
        && num4 * num4 < num5
        && left.artifical_water == right.artifical_water
        && left.topology == right.topology
}

/// port: WaterLevel.InitialValidate
#[crate::probe::hit]
pub fn initial_validate(min_y: f32, max_y: f32, water_height: f32, terrain_height: f32) -> WaterInfo {
    let mut r = WaterInfo { is_valid: true, ..Default::default() };
    if min_y > water_height {
        r.is_valid = false;
    } else if max_y < terrain_height - 1.0 {
        r.is_valid = false;
    }
    if r.is_valid && terrain_height >= water_height + 0.015 {
        r.is_valid = false;
    }
    r
}

/// port: WaterLevel.GetWaterInfo(Vector3,Boolean,Boolean,BaseEntity)
#[crate::probe::hit]
pub fn get_water_info(q: &dyn WaterQueries, pos: Vec3, waves: bool, volumes: bool, for_entity: Option<u64>) -> WaterInfo {
    let mut r = WaterInfo::default();
    let mut num = q.water_level(pos, waves);
    let num2 = q.terrain_height(pos).unwrap_or(0.0);
    r.is_valid = true;
    if pos.y > num {
        r.is_valid = false;
    } else if pos.y < num2 - 1.0 {
        r.is_valid = false;
    }
    let mut flag = false;
    if !r.is_valid && volumes {
        r = q.volumes_at(pos, for_entity);
        if r.is_valid {
            flag = true;
            num = r.surface_level;
        }
    }
    if r.is_valid && q.ignore_at(pos) {
        r.is_valid = false;
        num = INVALID_WATER_HEIGHT;
    }
    r.current_depth = mathf::max(0.0, num - pos.y);
    if !flag {
        r.overall_depth = mathf::max(0.0, num - num2);
    }
    r.surface_level = num;
    r.terrain_height = num2;
    r
}

/// port: WaterLevel.GetWaterInfo(Bounds,Boolean,Boolean,BaseEntity)
#[crate::probe::hit]
pub fn get_water_info_bounds(q: &dyn WaterQueries, bounds: &Bounds, waves: bool, volumes: bool, for_entity: Option<u64>) -> WaterInfo {
    let mut r = WaterInfo::default();
    let mut num = q.water_level(bounds.center, waves);
    // TODO(exact): this overload tests `(bool)TerrainMeta.HeightMap` only (no `isInitialized`)
    let num2 = q.terrain_height(bounds.center).unwrap_or(0.0);
    r.is_valid = true;
    if min_y(bounds) > num {
        r.is_valid = false;
    } else if max_y(bounds) < num2 - 1.0 {
        r.is_valid = false;
    }
    if !r.is_valid && volumes {
        r = q.volumes_in(bounds, for_entity);
        if r.is_valid {
            num = r.surface_level;
        }
    }
    if r.is_valid && q.ignore_in(bounds) {
        r.is_valid = false;
        num = INVALID_WATER_HEIGHT;
    }
    r.current_depth = mathf::max(0.0, num - min_y(bounds));
    r.overall_depth = mathf::max(0.0, num - num2);
    r.surface_level = num;
    r.terrain_height = num2;
    r
}

/// port: WaterLevel.GetWaterInfo(Vector3,Vector3,Single,Boolean,Boolean,BaseEntity)
#[crate::probe::hit]
pub fn get_water_info_along(q: &dyn WaterQueries, start: Vec3, end: Vec3, radius: f32, waves: bool, volumes: bool, for_entity: Option<u64>) -> WaterInfo {
    let vector = unity::scale_v(unity::add_v(start, end), 0.5);
    let num = mathf::min(start.y, end.y) - radius;
    let num2 = mathf::max(start.y, end.y) + radius;
    let mut num3 = q.water_level(vector, waves);
    let num4 = q.terrain_height(vector).unwrap_or(0.0);
    let mut r = initial_validate(num, num2, num3, num4);
    if !r.is_valid && volumes {
        r = q.volumes_along(start, end, radius, for_entity);
        if r.is_valid {
            num3 = r.surface_level;
        }
    }
    if r.is_valid && q.ignore_along(start, end, radius) {
        let pos = v3(vector.x, mathf::lerp_exact(num, num2, 0.75), vector.z);
        if !q.ignore_at(pos) {
            num3 = mathf::min(num3, pos.y);
        } else {
            r.is_valid = false;
            num3 = INVALID_WATER_HEIGHT;
        }
    }
    r.current_depth = mathf::max(0.0, num3 - num);
    r.overall_depth = mathf::max(0.0, num3 - num4);
    r.surface_level = num3;
    r.terrain_height = num4;
    r
}

/// port: WaterLevel.Factor(WaterInfo&,Vector3,Vector3,Single)
#[crate::probe::hit]
pub fn factor_along(info: &WaterInfo, start: Vec3, end: Vec3, radius: f32) -> f32 {
    if !info.is_valid {
        return 0.0;
    }
    mathf::inverse_lerp_exact(mathf::min(start.y, end.y) - radius, mathf::max(start.y, end.y) + radius, info.surface_level)
}

/// port: WaterLevel.Factor(Vector3,Vector3,Single,Boolean,Boolean,BaseEntity)
#[crate::probe::hit]
pub fn factor_along_query(q: &dyn WaterQueries, start: Vec3, end: Vec3, radius: f32, waves: bool, volumes: bool, for_entity: Option<u64>) -> f32 {
    factor_along(&get_water_info_along(q, start, end, radius, waves, volumes, for_entity), start, end, radius)
}

/// `bounds.size == Vector3.zero` → `size = 0.1`.
fn min_size(bounds: &Bounds) -> Bounds {
    let size = unity::scale_v(bounds.extents, 2.0);
    if unity::eq_v(size, Vec3::ZERO) {
        Bounds::from_size(bounds.center, v3(0.1, 0.1, 0.1))
    } else {
        *bounds
    }
}

/// port: WaterLevel.Factor(WaterInfo&,Bounds)
#[crate::probe::hit]
pub fn factor_bounds(info: &WaterInfo, bounds: &Bounds) -> f32 {
    let b = min_size(bounds);
    if !info.is_valid {
        return 0.0;
    }
    mathf::inverse_lerp_exact(min_y(&b), max_y(&b), info.surface_level)
}

/// port: WaterLevel.Factor(Bounds,Boolean,Boolean,BaseEntity)
#[crate::probe::hit]
pub fn factor(q: &dyn WaterQueries, bounds: &Bounds, waves: bool, volumes: bool, for_entity: Option<u64>) -> f32 {
    let b = min_size(bounds);
    let info = get_water_info_bounds(q, &b, waves, volumes, for_entity);
    if info.is_valid { mathf::inverse_lerp_exact(min_y(&b), max_y(&b), info.surface_level) } else { 0.0 }
}

/// port: WaterLevel.GetWaterAndTerrainSurface
#[crate::probe::hit]
pub fn get_water_and_terrain_surface(q: &dyn WaterQueries, pos: Vec3, waves: bool, volumes: bool, for_entity: Option<u64>) -> (f32, f32) {
    let info = get_water_info(q, pos, waves, volumes, for_entity);
    (info.surface_level, info.terrain_height)
}

/// port: WaterLevel.GetOverallWaterDepth
#[crate::probe::hit]
pub fn get_overall_water_depth(q: &dyn WaterQueries, pos: Vec3, waves: bool, volumes: bool, for_entity: Option<u64>) -> f32 {
    get_water_info(q, pos, waves, volumes, for_entity).overall_depth
}

/// port: BaseEntity.WaterTestFromVolumes(Vector3,WaterInfo&) — the first `WaterVolume` in
/// `triggers` whose `Test` passes; `test` is `None` for a trigger that is no `WaterVolume`. The
/// Bounds and capsule overloads are the same loop over their `Test` overload.
#[crate::probe::hit]
pub fn water_test_from_volumes<T>(triggers: Option<&[T]>, mut test: impl FnMut(&T) -> Option<Option<WaterInfo>>) -> (bool, WaterInfo) {
    for t in triggers.into_iter().flatten() {
        if let Some(Some(info)) = test(t) {
            return (true, info);
        }
    }
    (false, WaterInfo::default())
}

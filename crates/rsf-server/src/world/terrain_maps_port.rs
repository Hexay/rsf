//! `ByteMap`, `TerrainPlacementMap.GetBlocked`, short-texel `GetHeight01`/`GetSlope` and the
//! world-edge distances (`ValidBounds`, `BoundsEx`, `TutorialIsland` groups). Breadth pass: unwired.

use rsf_physics::Vec3 as PVec3;

use crate::math::cast::MonoClamp;
use rsf_physics::vanilla::Bounds;

use super::layers::index;
use super::terrain_meta_port::{TerrainMeta, inner_dist_to_edge_2d};
use crate::math::mathf;

/// `ByteMap`: `size`² texels of `bytes` big-endian bytes each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteMap {
    size: i32,
    bytes: i32,
    values: Vec<u8>,
}

impl ByteMap {
    pub fn new(size: i32, bytes: i32) -> Self {
        Self { size, bytes, values: vec![0; (bytes * size * size) as usize] }
    }

    /// port: ByteMap.get_Size
    #[crate::probe::hit]
    pub fn get_size(&self) -> i32 {
        self.size
    }

    fn offset(&self, x: i32, y: i32) -> usize {
        (y * self.bytes * self.size + x * self.bytes) as usize
    }

    /// port: ByteMap.get_Item — `bytes` other than 1..=3 read four.
    #[crate::probe::hit]
    pub fn get_item(&self, x: i32, y: i32) -> u32 {
        let n = self.offset(x, y);
        let v = |i: usize| u32::from(self.values[n + i]);
        match self.bytes {
            1 => v(0),
            2 => (v(0) << 8) | v(1),
            3 => (v(0) << 16) | (v(1) << 8) | v(2),
            _ => (v(0) << 24) | (v(1) << 16) | (v(2) << 8) | v(3),
        }
    }

    /// port: ByteMap.set_Item
    #[crate::probe::hit]
    pub fn set_item(&mut self, x: i32, y: i32, value: u32) {
        let n = self.offset(x, y);
        let len = match self.bytes {
            1..=3 => self.bytes as usize,
            _ => 4,
        };
        for i in 0..len {
            self.values[n + i] = (value >> (8 * (len - 1 - i))) as u8;
        }
    }
}

/// `TerrainPlacementMap`: `src` is `res`² row-major (`z * res + x`).
#[derive(Debug, Clone, Default)]
pub struct PlacementMap {
    pub is_enabled: bool,
    pub res: i32,
    pub src: Vec<bool>,
}

impl PlacementMap {
    /// port: TerrainPlacementMap.GetBlocked(int,int)
    #[crate::probe::hit]
    pub fn get_blocked_at(&self, x: i32, z: i32) -> bool {
        if !self.is_enabled || self.res <= 0 {
            return false;
        }
        self.src[(z * self.res + x) as usize]
    }

    /// port: TerrainPlacementMap.GetBlocked(float,float)
    #[crate::probe::hit]
    pub fn get_blocked(&self, norm_x: f32, norm_z: f32) -> bool {
        let res = self.res.max(1) as usize;
        self.get_blocked_at(index(res, norm_x) as i32, index(res, norm_z) as i32)
    }

    /// port: TerrainPlacementMap.GetBlocked(float,float,float) — any texel in the square of
    /// `radius`; reads `src` without the `isEnabled` check (as vanilla).
    #[crate::probe::hit]
    pub fn get_blocked_radius(&self, t: &TerrainMeta, norm_x: f32, norm_z: f32, radius: f32) -> bool {
        let res = self.res.max(1) as usize;
        let num = super::terrain_meta_port::one_over_size(t).x * radius;
        let (x0, x1) = (index(res, norm_x - num), index(res, norm_x + num));
        let (z0, z1) = (index(res, norm_z - num), index(res, norm_z + num));
        (z0..=z1).any(|i| (x0..=x1).any(|j| self.src[i * self.res as usize + j]))
    }
}

/// port: TerrainMap.ForEach(Single,Single,Single,Action`2) — every texel of the normalized square,
/// rows (z) outer.
#[crate::probe::hit]
pub fn for_each(res: usize, norm_x: f32, norm_z: f32, norm_radius: f32, mut action: impl FnMut(usize, usize)) {
    let (x0, x1) = (index(res, norm_x - norm_radius), index(res, norm_x + norm_radius));
    let (z0, z1) = (index(res, norm_z - norm_radius), index(res, norm_z + norm_radius));
    for i in z0..=z1 {
        for j in x0..=x1 {
            action(j, i);
        }
    }
}

/// `BitUtility.Short2Float` (Facepunch.System), the scale `world::height` uses.
fn short2float(s: i16) -> f32 {
    f32::from(s) * 3.051944e-5
}

/// port: TerrainHeightMap.GetHeight01(int,int) — `src[z * res + x]`.
#[crate::probe::hit]
pub fn height01_at(src: &[i16], res: usize, x: usize, z: usize) -> f32 {
    short2float(src[z * res + x])
}

/// port: TerrainWaterMap.GetHeight01(float,float) — bilinear with `Mathf.Lerp`, the far texel
/// clamped to `res - 1`.
#[crate::probe::hit]
pub fn water_height01(src: &[i16], res: usize, norm_x: f32, norm_z: f32) -> f32 {
    let num = res as i32 - 1;
    let fx = norm_x * num as f32;
    let fz = norm_z * num as f32;
    let x0 = crate::math::cast::f32_i32(fx).mono_clamp(0, num);
    let z0 = crate::math::cast::f32_i32(fz).mono_clamp(0, num);
    let x1 = (x0 + 1).min(num);
    let z1 = (z0 + 1).min(num);
    let h = |x: i32, z: i32| height01_at(src, res, x as usize, z as usize);
    let a = mathf::lerp_exact(h(x0, z0), h(x1, z0), fx - x0 as f32);
    let b = mathf::lerp_exact(h(x0, z1), h(x1, z1), fx - x0 as f32);
    mathf::lerp_exact(a, b, fz - z0 as f32)
}

/// port: TerrainHeightMap.GetSlope(int,int) — `Vector3.Angle(up, normal)`; `normal` is
/// `GetNormal(x, z)` (rsf-physics terrain).
#[crate::probe::hit]
pub fn slope(normal: PVec3) -> f32 {
    crate::math::unity::angle_v(rsf_physics::v3(0.0, 1.0, 0.0), normal)
}

/// port: BoundsEx.InnerDistToEdge2D
#[crate::probe::hit]
pub fn bounds_inner_dist_to_edge_2d(b: &Bounds, p: PVec3) -> f32 {
    let (min, max) = (b.center - b.extents, b.center + b.extents);
    let a = (p.x - min.x).abs();
    let a2 = (p.x - max.x).abs();
    let a3 = (p.z - min.z).abs();
    let b2 = (p.z - max.z).abs();
    mathf::min(a, mathf::min(a2, mathf::min(a3, b2)))
}

/// port: ValidBounds.DistToWorldEdge2D — `inside` = `IsInsideInnerBounds(vPos)`; `terrain` is
/// `TerrainMeta` when its `TerrainRenderer` exists.
#[crate::probe::hit]
pub fn dist_to_world_edge_2d(world_bounds: &Bounds, terrain: Option<&TerrainMeta>, inside: bool, p: PVec3) -> f32 {
    if !inside {
        return -1.0;
    }
    let num = bounds_inner_dist_to_edge_2d(world_bounds, p);
    match terrain {
        Some(t) => mathf::min(num, inner_dist_to_edge_2d(t, p)),
        None => num,
    }
}

/// port: ValidBounds.TestDist — `float.MaxValue` without a `ValidBounds` or for an entity in a
/// tutorial group; `dist` is the instance's DistToWorldEdge2D.
#[crate::probe::hit]
pub fn test_dist(has_valid_bounds: bool, entity_group: Option<u32>, dist: impl FnOnce() -> f32) -> f32 {
    if !has_valid_bounds {
        return f32::MAX;
    }
    if entity_group.is_some_and(is_tutorial_network_group) {
        return f32::MAX;
    }
    dist()
}

/// port: TutorialIsland.IsTutorialNetworkGroup
#[crate::probe::hit]
pub fn is_tutorial_network_group(grp: u32) -> bool {
    (100..1000).contains(&grp)
}

/// port: TutorialIsland.GetTutorialGroupId
#[crate::probe::hit]
pub fn get_tutorial_group_id(index: i32) -> u32 {
    (100 + index) as u32
}

/// port: TutorialIsland.IsOnDeepSeaPortalSide — `direction` = `DeepSeaManager.GetEntrancePortalDirection()`.
#[crate::probe::hit]
pub fn is_on_deep_sea_portal_side(direction: i32, bounds: &Bounds) -> bool {
    match direction {
        1 => bounds.center.z >= 0.0,
        3 => bounds.center.z <= 0.0,
        2 => bounds.center.x >= 0.0,
        4 => bounds.center.x <= 0.0,
        _ => false,
    }
}

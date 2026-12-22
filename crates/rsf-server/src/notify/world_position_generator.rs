//! `WorldPositionGenerator`: a mission's random world position, from a byte quadtree over the
//! asset's `SpawnFilter`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::mission_instance_port::{BlockedPoints, GeneratorDistances};
use crate::physics::Physics;
use crate::rand::{unpinned_range_int, unpinned_value};
use crate::spawn::quadtree::{ByteQuadtree, Node};
use crate::truth::position_generators::WorldGeneratorDef;
use crate::world::layers::TerrainLayers;

/// `float.Epsilon`: at or under it `CheckSphereRadius` means no sphere check.
const NO_SPHERE: f32 = f32::from_bits(1);
/// `PositionGenerator.TryAlignToGround`'s layers.
const ALIGN_MASK: i32 = 1_218_652_417;

/// `UnityEngine.Rect`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    fn max(&self) -> (f32, f32) {
        (self.w + self.x, self.h + self.y)
    }

    /// `Rect.Contains(Vector2)`: the far edges are outside.
    fn contains(&self, (x, y): (f32, f32)) -> bool {
        let m = self.max();
        x >= self.x && x < m.0 && y >= self.y && y < m.1
    }

    fn holds(&self, o: &Rect) -> bool {
        self.contains((o.x, o.y)) && self.contains(o.max())
    }

    fn overlaps(&self, o: &Rect) -> bool {
        let (a, b) = (self.max(), o.max());
        b.0 > self.x && o.x < a.0 && b.1 > self.y && o.y < a.1
    }
}

/// One asset's state: `_quadtree`, `_origin`, `_area` and `_processedValuesCache` (each list keeps
/// the order its discarded candidates left).
#[derive(Debug, Clone)]
pub struct WorldSampler {
    def: WorldGeneratorDef,
    tree: ByteQuadtree,
    origin: PVec3,
    area: PVec3,
    cache: HashMap<[u32; 5], Vec<Rect>>,
}

impl WorldSampler {
    /// port: WorldPositionGenerator.PrecalculatePositions — `None` for an asset with a slope check.
    // TODO(exact): MaxSlopeRadius (DungeonGen, only the test provider's dungeonmission)
    #[crate::probe::hit]
    pub fn new(def: &WorldGeneratorDef, layers: &TerrainLayers, origin: PVec3, area: PVec3) -> Option<Self> {
        if def.max_slope_radius > 0.0 {
            return None;
        }
        let res = crate::math::cast::f32_u32(layers.size * 0.25).next_power_of_two() as usize;
        let axes: Vec<_> = (0..res).map(|i| layers.axis((i as f32 + 0.5) / res as f32)).collect();
        let mut map = Vec::with_capacity(res * res);
        for &z in &axes {
            for &x in &axes {
                let f = def.filter.factor_axes(layers, x, z);
                map.push(if f >= def.cutoff { crate::math::cast::f32_u8(255.0 * f) } else { 0 });
            }
        }
        Some(Self { def: def.clone(), tree: ByteQuadtree::new(&map), origin, area, cache: HashMap::new() })
    }

    /// port: WorldPositionGenerator.GetElementRect
    #[crate::probe::hit]
    fn element_rect(&self, n: Node) -> Rect {
        let k = 1.0 / (1u32 << (self.tree.root().level - n.level)) as f32;
        let (x, y) = (n.x as f32 * k, n.y as f32 * k);
        Rect::new(self.origin.x + x * self.area.x, self.origin.z + y * self.area.z, self.area.x * k, self.area.z * k)
    }

    /// TrySample's candidates: the leaves whose rect meets the inclusion square and isn't inside
    /// the exclusion one, in the order its work list (swap-remove, children appended) leaves them.
    fn candidates(&self, inclusion: &Rect, exclusion: &Rect) -> Vec<Rect> {
        let mut out = Vec::new();
        let mut list = vec![self.tree.root()];
        let mut j = 0;
        while j < list.len() {
            let n = list[j];
            if n.level == 0 {
                out.push(self.element_rect(n));
                j += 1;
                continue;
            }
            list.swap_remove(j);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let child = Node { x: n.x * 2 + dx, y: n.y * 2 + dy, level: n.level - 1 };
                if self.tree.value(child) == 0 {
                    continue;
                }
                let r = self.element_rect(child);
                if r.overlaps(inclusion) && !exclusion.holds(&r) {
                    list.push(child);
                }
            }
        }
        out
    }

    /// port: WorldPositionGenerator.TrySample
    #[crate::probe::hit]
    pub fn try_sample(&mut self, world: &mut World, blocked: &BlockedPoints, origin: PVec3, (min, max): (f32, f32), (min_2x, max_2x): (f32, f32)) -> Option<PVec3> {
        const SITE: &str = "WorldPositionGenerator.TrySample";
        let key = [origin.x, origin.y, origin.z, min, max].map(f32::to_bits);
        let mut rects = match self.cache.remove(&key) {
            Some(r) => r,
            None => self.candidates(&Rect::new(origin.x - max, origin.z - max, max_2x, max_2x), &Rect::new(origin.x - min, origin.z - min, min_2x, min_2x)),
        };
        let taken: Vec<Rect> = blocked.0.values().flatten().map(|p| Rect::new(p.x - 10.0, p.z - 10.0, 20.0, 20.0)).collect();
        let mut end = rects.len();
        let mut found = None;
        while end > 0 {
            let i = unpinned_range_int(world, SITE, 0, end as i32) as usize;
            found = self.candidate(world, &taken, &rects[i]);
            if found.is_some() {
                break;
            }
            end -= 1;
            rects.swap(i, end);
        }
        self.cache.insert(key, rects);
        found
    }

    /// port: WorldPositionGenerator.IsCandidateValid
    #[crate::probe::hit]
    fn candidate(&self, world: &mut World, taken: &[Rect], r: &Rect) -> Option<PVec3> {
        const SITE: &str = "WorldPositionGenerator.<TrySample>g__IsCandidateValid|14_0";
        if taken.iter().any(|b| b.holds(r)) {
            return None;
        }
        let height = |w: &World, p: PVec3| w.resource::<Physics>().world.terrain_height(p.x, p.z);
        let mut p = if self.def.check_sphere_radius <= NO_SPHERE {
            let (u, v) = (unpinned_value(world, SITE), unpinned_value(world, SITE));
            rsf_physics::v3(r.x + r.w * u, 0.0, r.y + r.h * v)
        } else {
            let mut c = rsf_physics::v3(r.x + r.w * 0.5, 0.0, r.y + r.h * 0.5);
            c.y = height(world, c);
            // Physics.CheckSphere without QueryTriggerInteraction: triggers count
            let filter = rsf_physics::QueryFilter::mask(self.def.check_sphere_mask).with_triggers();
            if world.resource::<Physics>().world.check_sphere(c, self.def.check_sphere_radius, &filter) {
                return None;
            }
            c
        };
        p.y = if self.def.above_water { crate::events::ch47::water_or_terrain_surface(world, p) } else { height(world, p) };
        align_to_ground(world, p)
    }
}

/// port: BaseMission.PositionGenerator.TryAlignToGround — `None` over an entity.
#[crate::probe::hit]
fn align_to_ground(world: &World, wish: PVec3) -> Option<PVec3> {
    let from = rsf_physics::v3(wish.x, wish.y + 50.0, wish.z);
    let filter = rsf_physics::QueryFilter::mask(ALIGN_MASK);
    match world.resource::<Physics>().world.raycast(from, rsf_physics::v3(0.0, -1.0, 0.0), 50.0, &filter) {
        None => Some(wish),
        Some(hit) if hit.owner != 0 => None,
        Some(hit) => Some(hit.point),
    }
}

/// `TryGetPosition`'s one or two `TrySample`s: `(min, max)`, then `(min, 2 max)` when allowed.
pub fn sample_position(world: &mut World, s: &mut WorldSampler, blocked: &BlockedPoints, near: PVec3, min: f32, max: f32, d: &GeneratorDistances, allow_double: bool) -> Option<PVec3> {
    let first = s.try_sample(world, blocked, near, (min, max), (d.min_2x, d.max_2x));
    if first.is_some() || !allow_double {
        return first;
    }
    s.try_sample(world, blocked, near, (min, d.max_2x), (d.min_2x, d.max_4x))
}

//! Port of `NetworkVisibilityGrid` (Assembly-CSharp/NetworkVisibilityGrid.cs): the world split
//! into layered square cells, each a network group; a subscriber sees the cells within a radius.
//! Pure geometry; group membership lives in `groups`.

use bevy_ecs::prelude::Resource;

use super::tiles::push_unique;
pub use super::tiles::tile_offsets;
use crate::math::Vec3;

pub const GLOBAL_GROUP: u32 = 0;
pub const LIMBO_GROUP: u32 = 1;
pub const MAIN_ISLAND_GROUP: u32 = 2;
/// `RoomGroupIdStart`: ids at or above it are room groups (none in M1).
const ROOM_GROUP_START: u32 = 4_288_413_696;
const LAYERS: usize = 15;
const DUNGEON_LAYER: usize = 10;

/// `EntityNetworkRange`; `BaseNetworkable.networkRange` defaults to Medium (BaseNetworkable.cs:292).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkRange {
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy)]
struct Layer {
    index: usize,
    cell_size: f32,
    half_grid: f32,
    half_cell: f32,
    cell_count: i32,
}

impl Layer {
    fn new(grid_size: f32, index: usize, cell_size: f32) -> Self {
        Self {
            index,
            cell_size,
            half_grid: grid_size / 2.0,
            half_cell: cell_size / 2.0,
            cell_count: ((grid_size + cell_size - 0.5) / cell_size) as i32,
        }
    }

    fn position_to_grid(&self, v: f32) -> i32 {
        (((v + self.half_grid) / self.cell_size) as i32).clamp(0, self.cell_count - 1)
    }

    fn grid_to_position(&self, i: i32) -> f32 {
        i as f32 * self.cell_size - self.half_grid
    }
}

#[derive(Resource, Debug, Clone)]
pub struct VisibilityGrid {
    start_id: u32,
    radius_near: i32,
    radius_far: i32,
    switch_tolerance: f32,
    caves_threshold: f32,
    tunnels_threshold: f32,
    dungeons_threshold: f32,
    dungeons_interval: f32,
    layers: Vec<Option<Layer>>,
    /// `GetTileOffsets(radius)` for radius 0..=radius_far.
    offsets: Vec<Vec<(i32, i32)>>,
}

impl VisibilityGrid {
    /// Field defaults of the class, except what the prefab overrides [inferred from
    /// out/tap/25675327]: `gridSize` 16384 (layer-1 cells around 256 for a 1000 m map), and the
    /// radii near 4 / far 8 (fields 1 / 2): a joining player's high-priority GroupEnters span 9
    /// cells (69, a radius-4 disc) per surface layer, the full set 17 cells (241).
    pub fn vanilla() -> Self {
        let (grid, base) = (16384.0, 32.0);
        let mut layers = vec![None; LAYERS];
        for (i, cell) in [
            (0, base * 0.5),
            (1, base),
            (2, base * 2.0),
            (3, base),
            (4, base),
            (5, base * 2.0),
        ] {
            layers[i] = Some(Layer::new(grid, i, cell));
        }
        // DynamicDungeonCellSize = dynamicDungeonsCellSize (field default 200) since 26139947.
        for (i, slot) in layers.iter_mut().enumerate().skip(DUNGEON_LAYER) {
            *slot = Some(Layer::new(grid, i, 200.0));
        }
        let radius_far = 8;
        Self {
            start_id: 1024,
            radius_near: 4,
            radius_far,
            switch_tolerance: 20.0,
            caves_threshold: -0.5,
            tunnels_threshold: -20.0,
            dungeons_threshold: 1000.0,
            dungeons_interval: 100.0,
            layers,
            offsets: (0..=radius_far).map(tile_offsets).collect(),
        }
    }

    fn layer(&self, i: usize) -> Option<&Layer> {
        self.layers.get(i).and_then(Option::as_ref)
    }

    /// `PositionToLayer`'s dungeon index: negative where `10 + FloorToInt(..)` wraps (y ≥ ~2.1e11).
    fn dungeon_layer(&self, y: f32) -> i32 {
        let n = crate::math::mathf::floor_to_int((y - self.dungeons_threshold) / self.dungeons_interval);
        (DUNGEON_LAYER as i32).wrapping_add(n).min(LAYERS as i32 - 1)
    }

    /// Whether vanilla's `GetID` (so `GetGroup`, `UpdateNetworkGroup`) throws at `pos`.
    pub fn get_id_throws(&self, pos: Vec3) -> bool {
        pos.y >= self.dungeons_threshold && self.dungeon_layer(pos.y) < 0
    }

    /// port: NetworkVisibilityGrid.PositionToLayer — no deep sea or cave overrides yet (TODO).
    /// Where vanilla throws (`get_id_throws`, tools/fuzz: y = 1e30) the top layer takes it.
    #[crate::probe::hit]
    pub fn position_to_layer(&self, pos: Vec3, terrain_y: f32, range: NetworkRange) -> usize {
        if pos.y >= self.dungeons_threshold {
            let i = self.dungeon_layer(pos.y);
            return if i < 0 { LAYERS - 1 } else { i as usize };
        }
        let depth = pos.y - terrain_y;
        if depth < self.tunnels_threshold {
            return 4;
        }
        if depth < self.caves_threshold {
            return 3;
        }
        match range {
            NetworkRange::Small => 0,
            NetworkRange::Medium => 1,
            NetworkRange::Large => 2,
        }
    }

    /// port: NetworkVisibilityGrid.GetID
    #[crate::probe::hit]
    pub fn group_id(&self, pos: Vec3, terrain_y: f32, range: NetworkRange) -> u32 {
        let li = self.position_to_layer(pos, terrain_y, range);
        let Some(l) = self.layer(li) else {
            return GLOBAL_GROUP;
        };
        self.coord_to_id(l.position_to_grid(pos.x), l.position_to_grid(pos.z), li)
    }

    fn coord_to_id(&self, x: i32, y: i32, layer: usize) -> u32 {
        let code = ((layer as u32 & 0xF) << 28) | ((x as u32 & 0x3FFF) << 14) | (y as u32 & 0x3FFF);
        self.start_id.wrapping_add(code)
    }

    /// port: NetworkVisibilityGrid.DeconstructGroupId
    #[crate::probe::hit]
    pub fn deconstruct(&self, id: u32) -> (i32, i32, usize) {
        let g = id.wrapping_sub(self.start_id);
        (
            ((g >> 14) & 0x3FFF) as i32,
            (g & 0x3FFF) as i32,
            ((g >> 28) & 0xF) as usize,
        )
    }

    /// `Group.restricted` of a grid cell: the dungeon layers (Layer.SetupGroup).
    pub fn is_restricted(&self, id: u32) -> bool {
        !self.is_special(id) && self.deconstruct(id).2 >= DUNGEON_LAYER
    }

    /// port: NetworkVisibilityGrid.IsGroupIdSpecial
    #[crate::probe::hit]
    pub fn is_special(&self, id: u32) -> bool {
        id < self.start_id || id >= ROOM_GROUP_START
    }

    /// port: NetworkVisibilityGrid.Layer.SetupGroup — the cell's bounds and `restricted`.
    #[crate::probe::hit]
    fn bounds(&self, id: u32) -> Option<(Vec3, Vec3, bool)> {
        let (x, y, li) = self.deconstruct(id);
        let l = self.layer(li)?;
        let mut min = Vec3::new(l.grid_to_position(x), 0.0, l.grid_to_position(y));
        let mut max = Vec3::new(min.x + l.cell_size, 0.0, min.z + l.cell_size);
        let restricted = li >= DUNGEON_LAYER;
        if restricted {
            min.y = self.dungeons_threshold
                + (li - DUNGEON_LAYER) as f32 * self.dungeons_interval
                + f32::EPSILON;
            max.y = min.y + self.dungeons_interval;
        } else {
            // Deep sea (5) bottoms out at DeepSeaBounds.min.y; unused until deep sea is ported.
            min.y = -10000.0;
            max.y = self.dungeons_threshold - f32::EPSILON;
        }
        Some((min, max, restricted))
    }

    /// port: NetworkVisibilityGrid.IsInside — hysteresis: stay while within `switchTolerance`
    /// (a squared distance, compared unsquared, as vanilla does).
    #[crate::probe::hit]
    pub fn is_inside(&self, id: u32, pos: Vec3, terrain_y: f32, range: NetworkRange) -> bool {
        if id >= ROOM_GROUP_START || self.is_special(id) {
            return false;
        }
        let Some((min, max, restricted)) = self.bounds(id) else {
            return false;
        };
        if self.position_to_layer(pos, terrain_y, range) != self.deconstruct(id).2 {
            return false;
        }
        let d = |v: f32, lo: f32, hi: f32| {
            if v < lo {
                lo - v
            } else if v > hi {
                v - hi
            } else {
                0.0
            }
        };
        let (dx, dy, dz) = (
            d(pos.x, min.x, max.x),
            d(pos.y, min.y, max.y),
            d(pos.z, min.z, max.z),
        );
        let sqr = dx * dx + dy * dy + dz * dz;
        sqr == 0.0 || (!restricted && sqr < self.switch_tolerance)
    }

    /// port: NetworkVisibilityGrid.GetFarDistanceForRange (no override convar)
    #[crate::probe::hit]
    pub fn far_distance(&self, range: NetworkRange) -> f32 {
        // Small/Medium/Large cell sizes = surface layers 0/1/2
        self.layer(range as usize).map_or(0.0, |l| self.radius_far as f32 * l.cell_size)
    }

    /// port: NetworkVisibilityGrid.GetVisibleFromFar (no override convars, no deep sea radius)
    #[crate::probe::hit]
    pub fn visible_from_far(&self, id: u32) -> Vec<u32> {
        self.visible_from(id, self.radius_far)
    }

    /// port: NetworkVisibilityGrid.GetVisibleFromNear (no override convar)
    #[crate::probe::hit]
    pub fn visible_from_near(&self, id: u32) -> Vec<u32> {
        self.visible_from(id, self.radius_near)
    }

    /// port: NetworkVisibilityGrid.GetVisibleFrom, with GetGlobalNetworkGroups first. Order is
    /// vanilla's `ListHashSet` insertion order: it decides the GroupEnter order.
    #[crate::probe::hit]
    pub fn visible_from(&self, id: u32, radius: i32) -> Vec<u32> {
        let mut out = vec![GLOBAL_GROUP];
        if !self.is_special(id) {
            out.push(MAIN_ISLAND_GROUP);
        }
        let (x, y, li) = self.deconstruct(id);
        let src = match (id >= self.start_id && id < ROOM_GROUP_START, self.layer(li)) {
            (true, Some(l)) if li < DUNGEON_LAYER => *l,
            // Hardcoded (Limbo …), room and dungeon groups are restricted: themselves only [inferred].
            _ => {
                push_unique(&mut out, id);
                return out;
            }
        };
        let targets: &[(usize, i32)] = match li {
            0..=2 => &[(0, radius), (1, radius), (2, radius), (3, radius / 2)],
            3 => &[(3, radius), (0, radius / 2), (1, radius / 2), (2, radius / 2), (4, radius / 2)],
            4 => &[(4, radius), (3, radius / 2)],
            _ => &[(5, radius)],
        };
        for &(ti, r) in targets {
            let Some((dst, cx, cy)) = self.convert_layer_coords(&src, x, y, ti) else {
                continue;
            };
            for &(ox, oy) in self.offsets(r) {
                let (gx, gy) = (cx + ox, cy + oy);
                if (0..dst.cell_count).contains(&gx) && (0..dst.cell_count).contains(&gy) {
                    push_unique(&mut out, self.coord_to_id(gx, gy, ti));
                }
            }
        }
        out
    }

    /// port: NetworkVisibilityGrid.ConvertLayerCoords
    #[crate::probe::hit]
    fn convert_layer_coords(&self, src: &Layer, x: i32, y: i32, dst: usize) -> Option<(Layer, i32, i32)> {
        let d = *self.layer(dst)?;
        if dst == src.index || (d.cell_size - src.cell_size).abs() < 1e-6 {
            return Some((d, x, y));
        }
        let to = |v: i32| v as f32 * src.cell_size + (src.half_cell - src.half_grid);
        Some((d, d.position_to_grid(to(x)), d.position_to_grid(to(y))))
    }

    fn offsets(&self, radius: i32) -> &[(i32, i32)] {
        let r = radius.clamp(0, self.radius_far) as usize;
        self.offsets.get(r).map_or(&[], Vec::as_slice)
    }
}

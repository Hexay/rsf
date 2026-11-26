//! Port of `NetworkVisibilityGrid` (Assembly-CSharp/NetworkVisibilityGrid.cs): the world split
//! into layered square cells, each a network group; a subscriber sees the cells within a radius.
//! Pure geometry; group membership lives in `groups`.

use bevy_ecs::prelude::Resource;

pub use super::tiles::tile_offsets;
use crate::math::Vec3;

pub mod grid_ids_port;
pub mod grid_port;
mod inside;
mod visible;

pub const GLOBAL_GROUP: u32 = 0;
pub const LIMBO_GROUP: u32 = 1;
pub const MAIN_ISLAND_GROUP: u32 = 2;
/// `BaseNetworkable.DeepSeaGroup`.
pub const DEEP_SEA_GROUP: u32 = 3;
/// `GetGlobalNetworkGroup(globalNetworkBehavior)`'s group id, by the behavior's name (truth decode).
pub fn global_network_group(behavior: &str) -> u32 {
    match behavior {
        "MainIsland" => MAIN_ISLAND_GROUP,
        "DeepSea" => DEEP_SEA_GROUP,
        _ => GLOBAL_GROUP,
    }
}

/// `RoomGroupIdStart`: ids at or above it are room groups (none in M1).
const ROOM_GROUP_START: u32 = 4_288_413_696;
const LAYERS: usize = 15;
const DUNGEON_LAYER: usize = 10;
/// `deepSeaLayer`: every position inside `DeepSeaBounds` (xz).
const DEEP_SEA_LAYER: usize = 5;
/// `ConVar.Net.visibilityRadiusDeepSea`.
const RADIUS_DEEP_SEA: i32 = 10;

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

    /// port: NetworkVisibilityGrid+Layer.PositionToGrid — Mono evaluates the sum and quotient in double
    /// (z 511.99976 + 8192 is 8704 in f32: cell 272 for vanilla's 271).
    #[crate::probe::hit]
    fn position_to_grid(&self, v: f32) -> i32 {
        (((f64::from(v) + f64::from(self.half_grid)) / f64::from(self.cell_size)) as i32).clamp(0, self.cell_count - 1)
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
            offsets: (0..=radius_far.max(RADIUS_DEEP_SEA)).map(tile_offsets).collect(),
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

    /// port: NetworkVisibilityGrid.PositionToLayer — no cave override yet (TODO).
    /// Where vanilla throws (`get_id_throws`, tools/fuzz: y = 1e30) the top layer takes it.
    #[crate::probe::hit]
    pub fn position_to_layer(&self, pos: Vec3, terrain_y: f32, range: NetworkRange) -> usize {
        if pos.y >= self.dungeons_threshold {
            let i = self.dungeon_layer(pos.y);
            return if i < 0 { LAYERS - 1 } else { i as usize };
        }
        if crate::deep_sea::is_inside_deep_sea(rsf_physics::v3(pos.x, 0.0, pos.z)) {
            return DEEP_SEA_LAYER;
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
        self.coord_to_id_checked(l.position_to_grid(pos.x), l.position_to_grid(pos.z), li as i32)
    }

    /// port: NetworkVisibilityGrid.AddGroups(int,Bounds,ListHashSet,bool) (layer, area) over the xz square `[min, max]` of a
    /// dungeon layer: each cell's id and its bounds' centre (xz) and floor (y), z-major.
    #[crate::probe::hit]
    pub fn dungeon_cells(&self, layer: usize, min: f32, max: f32) -> Vec<(u32, Vec3)> {
        let Some(l) = self.layer(layer).filter(|_| layer >= DUNGEON_LAYER) else { return Vec::new() };
        let lo = (((min + l.half_grid) / l.cell_size).ceil() as i32).max(0);
        let hi = crate::math::mathf::floor_to_int((max + l.half_grid) / l.cell_size).min(l.cell_count) - 1;
        let floor = self.dungeons_threshold + (layer - DUNGEON_LAYER) as f32 * self.dungeons_interval;
        let centre = |i: i32| l.grid_to_position(i) + l.half_cell;
        (lo..=hi).flat_map(|z| (lo..=hi).map(move |x| (x, z))).map(|(x, z)| (self.coord_to_id(x, z, layer), Vec3::new(centre(x), floor, centre(z)))).collect()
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

    /// A grid cell (not special, not a room) on the deep sea layer.
    fn is_deep_sea_cell(&self, id: u32) -> bool {
        !self.is_special(id) && self.deconstruct(id).2 == DEEP_SEA_LAYER
    }

    /// port: NetworkVisibilityGrid.GetFarDistanceForRange (no override convar)
    #[crate::probe::hit]
    pub fn far_distance(&self, range: NetworkRange) -> f32 {
        // Small/Medium/Large cell sizes = surface layers 0/1/2
        self.layer(range as usize).map_or(0.0, |l| self.radius_far as f32 * l.cell_size)
    }
}

#[cfg(test)]
mod tests {
    use super::VisibilityGrid;

    /// Vanilla taps' GroupChanges at f32/f64-disagreeing positions (hunt-13/s28 ent 38630, rtclocks2's s6 ent 31994).
    #[test]
    fn position_to_grid_is_double() {
        let g = VisibilityGrid::vanilla();
        let cell = |layer: usize, bits: u32| g.layer(layer).unwrap().position_to_grid(f32::from_bits(bits));
        assert_eq!(cell(1, 0xc418_0001), 236); // -608.00006: f32 gives 237
        assert_eq!(cell(2, 0x442f_fff9), 138); // 703.99957: f32 gives 139
    }
}

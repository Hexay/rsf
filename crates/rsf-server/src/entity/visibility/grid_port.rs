//! `NetworkVisibilityGrid` group-id helpers and lazily created `Group` objects
//! (NetworkVisibilityGrid.cs:167-177, 310-411, 426-481, 508-541, 630-756, 845-857).
//! Breadth pass: unwired. A `Group` is its id here; which ones exist lives in `GridGroups`.

use bevy_ecs::prelude::Resource;

use super::super::tiles::{push_unique, tile_offsets};
pub use super::grid_ids_port::*;
use super::{DEEP_SEA_GROUP, DEEP_SEA_LAYER, GLOBAL_GROUP, LAYERS, Layer, MAIN_ISLAND_GROUP, NetworkRange, VisibilityGrid};
use crate::math::{Vec3, mathf};

const ROOM_CHUNK_BITS: i32 = 12;
const ROOM_CHUNK_SIZE: usize = 4096;
const ROOM_CHUNKS: usize = 1600;

/// The `Group` instances vanilla has created: `_hardcodedGroups`, each `Layer.Groups`, `_roomGroups`.
#[derive(Resource, Debug, Clone)]
pub struct GridGroups {
    pub hardcoded: Vec<bool>,
    pub layers: Vec<Vec<bool>>,
    pub rooms: Option<Vec<Option<Vec<bool>>>>,
}

impl GridGroups {
    /// port: NetworkVisibilityGrid.Awake — the group arrays (the tile-offset warmup is `tile_offsets`).
    #[crate::probe::hit]
    pub fn new(grid: &VisibilityGrid) -> Self {
        let layers = (0..LAYERS).map(|i| grid.layer(i).map_or(Vec::new(), |l| vec![false; (l.cell_count * l.cell_count) as usize])).collect();
        Self { hardcoded: vec![false; grid.start_id as usize], layers, rooms: None }
    }
}

impl VisibilityGrid {
    /// port: NetworkVisibilityGrid.SmallCellSize — `baseCellSize * 0.5` (layer 1's cell is `baseCellSize`).
    #[crate::probe::hit]
    pub fn small_cell_size(&self) -> f32 {
        self.default_cell_size() * 0.5
    }

    /// port: NetworkVisibilityGrid.DefaultCellSize
    #[crate::probe::hit]
    pub fn default_cell_size(&self) -> f32 {
        self.layer(1).map_or(32.0, |l| l.cell_size)
    }

    /// port: NetworkVisibilityGrid.LargeCellSize
    #[crate::probe::hit]
    pub fn large_cell_size(&self) -> f32 {
        self.default_cell_size() * 2.0
    }

    /// port: NetworkVisibilityGrid.MaxPositionalGroupId
    #[crate::probe::hit]
    pub fn max_positional_group_id(&self) -> u64 {
        (self.start_id as i32).wrapping_add(encode_coord(16383, 16383, 14) as i32) as u32 as u64
    }

    /// port: NetworkVisibilityGrid.CoordToIDUnchecked — its `Assert`s only log.
    #[crate::probe::hit]
    pub fn coord_to_id_unchecked(&self, x: i32, y: i32, layer: i32) -> u32 {
        self.start_id.wrapping_add(encode_coord(x, y, layer))
    }

    /// port: NetworkVisibilityGrid.CoordToID — layer/cell-range `Assert`s only log.
    #[crate::probe::hit]
    pub fn coord_to_id_checked(&self, x: i32, y: i32, layer: i32) -> u32 {
        self.coord_to_id_unchecked(x, y, layer)
    }

    /// port: NetworkVisibilityGrid.GetGroup(UInt32) — the id, creating its `Group`.
    #[crate::probe::hit]
    pub fn get_group(&self, groups: &mut GridGroups, id: u32) -> u32 {
        if is_room_group_id(id) {
            return self.get_or_create_room_group(groups, id);
        }
        if id < self.start_id {
            return get_or_create_from_hardcoded(&mut groups.hardcoded, id);
        }
        let (x, y, li) = self.deconstruct(id);
        self.get_or_create_from_layer_index(groups, x, y, li)
    }

    /// port: NetworkVisibilityGrid.GetGroup(Vector3,EntityNetworkRange) — `None` for id 0.
    /// TODO(exact): GetID's tutorial-island bounds (`TerrainMeta.IsPointWithinTutorialBounds`) and
    /// the `network_group_debug` log.
    #[crate::probe::hit]
    pub fn get_group_at(&self, groups: &mut GridGroups, pos: Vec3, terrain_y: f32, range: NetworkRange) -> Option<u32> {
        let id = self.group_id(pos, terrain_y, range);
        if id == 0 {
            return None;
        }
        Some(self.get_group(groups, id))
    }

    /// port: NetworkVisibilityGrid.GetOrCreateFromLayer(Int32,Int32,Int32)
    #[crate::probe::hit]
    pub fn get_or_create_from_layer_index(&self, groups: &mut GridGroups, x: i32, y: i32, layer: usize) -> u32 {
        // gotcha: vanilla indexes `_layers[layerInd]` unchecked; a missing layer is a NullReferenceException.
        let Some(l) = self.layer(layer) else { return GLOBAL_GROUP };
        self.get_or_create_from_layer(groups, x, y, l)
    }

    /// port: NetworkVisibilityGrid.GetOrCreateFromLayer(Int32,Int32,Layer) — `SetupGroup` is `bounds`.
    #[crate::probe::hit]
    pub(super) fn get_or_create_from_layer(&self, groups: &mut GridGroups, x: i32, y: i32, l: &Layer) -> u32 {
        let i = (y * l.cell_count + x) as usize;
        if let Some(slot) = groups.layers.get_mut(l.index).and_then(|v| v.get_mut(i)) {
            *slot = true;
        }
        self.coord_to_id_unchecked(x, y, l.index as i32)
    }

    /// port: NetworkVisibilityGrid.GetOrCreateRoomGroup — the chunked `_roomGroups` (restricted groups).
    #[crate::probe::hit]
    pub fn get_or_create_room_group(&self, groups: &mut GridGroups, id: u32) -> u32 {
        let rooms = groups.rooms.get_or_insert_with(|| vec![None; ROOM_CHUNKS]);
        let n = room_group_index(id);
        if let Some(chunk) = rooms.get_mut((n >> ROOM_CHUNK_BITS) as usize) {
            chunk.get_or_insert_with(|| vec![false; ROOM_CHUNK_SIZE])[(n & 0xFFF) as usize] = true;
        }
        id
    }

    /// port: NetworkVisibilityGrid.TryGetRoomGroup
    #[crate::probe::hit]
    pub fn try_get_room_group(&self, groups: &GridGroups, id: u32) -> bool {
        let Some(rooms) = &groups.rooms else { return false };
        let n = room_group_index(id);
        rooms.get((n >> ROOM_CHUNK_BITS) as usize).and_then(Option::as_ref).is_some_and(|c| c[(n & 0xFFF) as usize])
    }

    /// port: NetworkVisibilityGrid.TryGetGroup
    #[crate::probe::hit]
    pub fn try_get_group(&self, groups: &GridGroups, id: u32) -> bool {
        if is_room_group_id(id) {
            return self.try_get_room_group(groups, id);
        }
        if id < self.start_id {
            return groups.hardcoded.get(id as usize).copied().unwrap_or(false);
        }
        let (x, y, li) = self.deconstruct(id);
        let Some(l) = self.layer(li) else { return false };
        groups.layers[li].get((y * l.cell_count + x) as usize).copied().unwrap_or(false)
    }

    /// port: NetworkVisibilityGrid.ForEach — the created groups of a layer, in array order.
    #[crate::probe::hit]
    pub fn for_each(&self, groups: &GridGroups, layer: usize, mut callback: impl FnMut(u32)) {
        let Some(l) = self.layer(layer) else { return };
        for (i, _) in groups.layers[layer].iter().enumerate().filter(|(_, c)| **c) {
            let i = i as i32;
            callback(self.coord_to_id_unchecked(i % l.cell_count, i / l.cell_count, layer as i32));
        }
    }

    /// port: NetworkVisibilityGrid.AddGroups(Int32,ListHashSet,Boolean)
    #[crate::probe::hit]
    pub fn add_groups_all(&self, groups: &mut GridGroups, layer: usize, out: &mut Vec<u32>, create: bool) {
        let Some(l) = self.layer(layer).copied() else { return };
        for i in 0..(l.cell_count * l.cell_count) {
            let (x, y) = (i % l.cell_count, i / l.cell_count);
            if !groups.layers[layer][i as usize] && !create {
                continue;
            }
            let id = self.get_or_create_from_layer(groups, x, y, &l);
            push_unique(out, id);
        }
    }

    /// port: NetworkVisibilityGrid.AddGroups(Int32,Bounds,ListHashSet,Boolean) — the xz cells whose
    /// corner lies in `[min, max]`, z-major.
    /// TODO(exact): Mathf.CeilToInt is not in rsf-unity (`ceil() as i32` here).
    #[crate::probe::hit]
    pub fn add_groups_in(&self, groups: &mut GridGroups, layer: usize, min: Vec3, max: Vec3, out: &mut Vec<u32>, create: bool) {
        let Some(l) = self.layer(layer).copied() else { return };
        let ceil = |v: f32| ((v + l.half_grid) / l.cell_size).ceil() as i32;
        let floor = |v: f32| mathf::floor_to_int((v + l.half_grid) / l.cell_size);
        let (x0, z0) = (ceil(min.x).max(0), ceil(min.z).max(0));
        let (x1, z1) = (floor(max.x).min(l.cell_count) - 1, floor(max.z).min(l.cell_count) - 1);
        for i in z0..=z1 {
            for j in x0..=x1 {
                if !groups.layers[layer][(i * l.cell_count + j) as usize] && !create {
                    continue;
                }
                let id = self.get_or_create_from_layer(groups, j, i, &l);
                push_unique(out, id);
            }
        }
    }

    /// port: NetworkVisibilityGrid.GetGlobalNetworkGroups — Global, then MainIsland or DeepSea for
    /// a grid cell (`visible_from` inlines the same).
    #[crate::probe::hit]
    pub fn get_global_network_groups(&self, groups: &mut GridGroups, id: u32, out: &mut Vec<u32>) {
        let global = self.get_group(groups, GLOBAL_GROUP);
        push_unique(out, global);
        if !self.is_special(id) {
            push_unique(out, if self.deconstruct(id).2 == DEEP_SEA_LAYER { DEEP_SEA_GROUP } else { MAIN_ISLAND_GROUP });
        }
    }

    /// port: NetworkVisibilityGrid.GetVisibleFromDistance — `FloorToInt(Min(r / baseCellSize, 1)) + 1`.
    #[crate::probe::hit]
    pub fn visible_from_distance(&self, id: u32, radius_world: f32) -> Vec<u32> {
        let r = mathf::floor_to_int(mathf::min(radius_world / self.default_cell_size(), 1.0)) + 1;
        self.visible_from(id, r)
    }

    /// port: NetworkVisibilityGrid.IsVisibleFromFar (no override convar)
    #[crate::probe::hit]
    pub fn is_visible_from_far(&self, from: u32, to: u32) -> bool {
        self.is_visible_from(from, to, self.radius_far)
    }

    /// port: NetworkVisibilityGrid.IsVisibleFromNear (no override convar)
    #[crate::probe::hit]
    pub fn is_visible_from_near(&self, from: u32, to: u32) -> bool {
        self.is_visible_from(from, to, self.radius_near)
    }

    /// port: NetworkVisibilityGrid.IsVisibleFrom — `isGlobal` is group 0; `restricted` per `is_group_restricted`.
    #[crate::probe::hit]
    pub fn is_visible_from(&self, from: u32, to: u32, radius: i32) -> bool {
        if to == GLOBAL_GROUP {
            return true;
        }
        if is_room_group_id(to) || is_room_group_id(from) {
            return false;
        }
        if from < self.start_id {
            return self.is_group_restricted(from) && from == to;
        }
        let (sx, sy, fl) = self.deconstruct(from);
        if fl == DEEP_SEA_LAYER {
            if to == DEEP_SEA_GROUP {
                return true;
            }
        } else if to == MAIN_ISLAND_GROUP {
            return true;
        }
        if self.is_group_restricted(from) {
            return from == to;
        }
        if to < self.start_id {
            return false;
        }
        let (tx, ty, tl) = self.deconstruct(to);
        let Some(src) = self.layer(fl).copied() else { return false };
        let Some((_, cx, cy)) = self.convert_layer_coords(&src, sx, sy, tl) else { return false };
        let d = (tx - cx, ty - cy);
        let r = match (fl, tl) {
            (0..=2, 0..=2) | (3, 3) | (4, 4) | (5, 5) => radius,
            (0..=2, 3) | (3, 0..=2) | (3, 4) | (4, 3) => radius / 2,
            _ => return false,
        };
        get_tile_offsets(r).contains(&d)
    }

    /// `Group.restricted`: room groups (GetOrCreateRoomGroup) and dungeon cells (SetupGroup).
    pub fn is_group_restricted(&self, id: u32) -> bool {
        is_room_group_id(id) || self.is_restricted(id)
    }
}

/// port: NetworkVisibilityGrid.GetTileOffsets — radius clamped to 0..=64 (the cache is unobservable).
#[crate::probe::hit]
pub fn get_tile_offsets(radius: i32) -> Vec<(i32, i32)> {
    tile_offsets(radius.clamp(0, 64))
}

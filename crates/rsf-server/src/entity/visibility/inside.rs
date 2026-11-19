//! A grid cell's bounds and the group-switch hysteresis (`Layer.SetupGroup`, `IsInside`).

use super::{DEEP_SEA_LAYER, DUNGEON_LAYER, NetworkRange, ROOM_GROUP_START, VisibilityGrid};
use crate::math::Vec3;

impl VisibilityGrid {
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
        } else if li == DEEP_SEA_LAYER {
            // DeepSeaBounds.min.y
            min.y = -2000.0;
            max.y = self.dungeons_threshold;
        } else {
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

    /// The deep sea layer's existing groups in `ForEachGroup(5)` order (cell index `y·count + x`).
    pub fn deep_sea_cells(&self, ids: impl Iterator<Item = u32>) -> Vec<u32> {
        let Some(l) = self.layer(DEEP_SEA_LAYER) else { return Vec::new() };
        let mut cells: Vec<(i64, u32)> = ids
            .filter(|&id| id >= self.start_id && id < ROOM_GROUP_START)
            .filter_map(|id| {
                let (x, y, li) = self.deconstruct(id);
                (li == DEEP_SEA_LAYER).then_some((y as i64 * l.cell_count as i64 + x as i64, id))
            })
            .collect();
        cells.sort_unstable();
        cells.into_iter().map(|c| c.1).collect()
    }
}

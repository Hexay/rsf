//! Which groups a cell sees: `GetVisibleFrom*` and the layer conversion they use.

use super::super::tiles::push_unique;
use crate::math::cast::MonoClamp;
use super::{DEEP_SEA_GROUP, DUNGEON_LAYER, GLOBAL_GROUP, Layer, MAIN_ISLAND_GROUP, RADIUS_DEEP_SEA, ROOM_GROUP_START, VisibilityGrid};

#[crate::probe::methods]
impl VisibilityGrid {
    /// port: NetworkVisibilityGrid.GetVisibleFromFar (no override convar): deep sea cells see
    /// `visibilityRadiusDeepSea` when it is larger.
    #[crate::probe::hit]
    pub fn visible_from_far(&self, id: u32) -> Vec<u32> {
        let r = if self.is_deep_sea_cell(id) { self.radius_far.max(RADIUS_DEEP_SEA) } else { self.radius_far };
        self.visible_from(id, r)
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
            out.push(if self.is_deep_sea_cell(id) { DEEP_SEA_GROUP } else { MAIN_ISLAND_GROUP });
        }
        let (x, y, li) = self.deconstruct(id);
        // Hardcoded groups (Limbo …) are not restricted: the globals only (a dead joiner leaves Limbo).
        if id < self.start_id {
            return out;
        }
        let src = match (id < ROOM_GROUP_START, self.layer(li)) {
            (true, Some(l)) if li < DUNGEON_LAYER => *l,
            // Room and dungeon groups are restricted: themselves only.
            _ => {
                push_unique(&mut out, id);
                return out;
            }
        };
        let targets: &[(usize, i32)] = match li {
            0..=2 => &[(0, radius), (1, radius), (2, radius), (3, radius / 2)],
            3 => &[
                (3, radius),
                (0, radius / 2),
                (1, radius / 2),
                (2, radius / 2),
                (4, radius / 2),
            ],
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
    pub(super) fn convert_layer_coords(
        &self,
        src: &Layer,
        x: i32,
        y: i32,
        dst: usize,
    ) -> Option<(Layer, i32, i32)> {
        let d = *self.layer(dst)?;
        if dst == src.index || (d.cell_size - src.cell_size).abs() < 1e-6 {
            return Some((d, x, y));
        }
        let to = |v: i32| v as f32 * src.cell_size + (src.half_cell - src.half_grid);
        Some((d, d.position_to_grid(to(x)), d.position_to_grid(to(y))))
    }

    fn offsets(&self, radius: i32) -> &[(i32, i32)] {
        let r = radius.mono_clamp(0, self.offsets.len() as i32 - 1) as usize;
        self.offsets.get(r).map_or(&[], Vec::as_slice)
    }
}

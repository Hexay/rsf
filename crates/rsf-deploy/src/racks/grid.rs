//! The weapon rack's cell grid: weapon footprints, free cells, placement search, the slots'
//! cell references, Load/Save.

use super::{BOARD, MountConfig, Rack, RackEnv, STAND, Slot};

/// `ProtoBuf.WeaponRackItem`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SavedSlot {
    pub item_id: i32,
    pub skin: u64,
    pub inventory_slot: i32,
    pub grid_slot_index: i32,
    pub rotation: i32,
    pub ammo_count: i32,
    pub ammo_max: i32,
    pub ammo_id: i32,
    pub condition: f32,
    pub ammo_types: i32,
    pub reload_time: f32,
}

impl Rack {
    /// port: WeaponRack.GetXYForIndex
    pub fn xy(&self, index: i32) -> (i32, i32) {
        (index % self.def.grid_x, index / self.def.grid_x)
    }

    /// port: WeaponRack.GetGridCellIndex
    pub fn cell_index(&self, x: i32, y: i32) -> i32 {
        if x < 0 || x >= self.def.grid_x || y < 0 || y >= self.def.grid_y {
            return -1;
        }
        y * self.def.grid_x + x
    }

    /// port: WeaponRack.GetWeaponSize
    pub fn weapon_size(&self, c: &MountConfig, rotation: i32) -> (i32, i32) {
        let board = self.def.kind == BOARD;
        let a = if board { c.x } else { c.z };
        let b = if board { c.y } else { c.x };
        if rotation != 0 && board { (b, a) } else { (a, b) }
    }

    /// port: WeaponRack.GetWeaponStart
    pub fn weapon_start(&self, mut target: (i32, i32), size: (i32, i32), clamp: bool) -> (i32, i32) {
        if self.def.kind == BOARD {
            target.0 -= size.0 / 2;
            target.1 -= size.1 / 2;
        }
        if clamp {
            target = (target.0.max(0), target.1.max(0));
        }
        target
    }

    /// port: WeaponRack.GetWeaponAtIndex — the slot covering grid cell `index`.
    pub fn weapon_at(&self, index: i32) -> Option<usize> {
        if index < 0 {
            return None;
        }
        self.cells.get(index as usize).copied().flatten()
    }

    /// port: WeaponRack.CanAcceptWeaponType
    pub fn can_accept_weapon_type(&self, c: &MountConfig) -> bool {
        !c.excluded.contains(&self.def.kind) && (self.def.custom == 0 || c.custom.contains(&self.def.custom))
    }

    /// port: WeaponRack.GridCellFree
    fn cell_free(&self, index: i32, ignore: Option<usize>) -> bool {
        match self.cells.get(index as usize).copied().flatten() {
            Some(s) => ignore == Some(s),
            None => true,
        }
    }

    /// port: WeaponRack.GridCellsFree
    pub fn cells_free(&self, c: &MountConfig, index: i32, rotation: i32, ignore: Option<usize>) -> bool {
        if index == -1 {
            return false;
        }
        let size = self.weapon_size(c, rotation);
        let start = self.weapon_start(self.xy(index), size, false);
        if start.0 < 0 || start.1 < 0 {
            return false;
        }
        for y in start.1..start.1 + size.1 {
            for x in start.0..start.0 + size.0 {
                let i = self.cell_index(x, y);
                if i == -1 || !self.cell_free(i, ignore) {
                    return false;
                }
            }
        }
        true
    }

    /// port: WeaponRack.GetBestPlacementCellIndex — the free placement nearest `target`
    /// (`Vector2Int.Distance`), first found on ties.
    pub fn best_placement(&self, mut target: (i32, i32), c: &MountConfig, rotation: i32, ignore: Option<usize>) -> i32 {
        if self.def.kind == STAND {
            target.1 = 0;
        }
        let index = self.cell_index(target.0, target.1);
        if self.cells_free(c, index, rotation, ignore) {
            return index;
        }
        let mut best = f32::MAX;
        let mut result = -1;
        let size = self.weapon_size(c, rotation);
        let start = self.weapon_start(target, size, true);
        for y in start.1..start.1 + size.1 + 1 {
            if self.def.kind == STAND && y != 0 {
                continue;
            }
            for x in start.0..start.0 + size.0 + 1 {
                let i = self.cell_index(x, y);
                if self.cells_free(c, i, rotation, ignore) {
                    let (dx, dy) = ((target.0 - x) as f32, (target.1 - y) as f32);
                    let d = f64::from(dx * dx + dy * dy).sqrt() as f32;
                    if d < best {
                        result = i;
                        best = d;
                    }
                }
            }
        }
        result
    }

    /// port: WeaponRack.SetGridCellContents — a footprint off the grid changes nothing.
    pub fn set_grid_cell_contents(&mut self, env: &mut dyn RackEnv, slot: usize, clear: bool) {
        let Some(s) = self.slots.get(slot).copied() else { return };
        let Some(c) = env.mount_config(s.item_def) else { return };
        let size = self.weapon_size(&c, s.rotation);
        let start = self.weapon_start(self.xy(s.grid_slot_index), size, false);
        if start.0 < 0 || start.1 < 0 || start.0 + size.0 > self.def.grid_x || start.1 + size.1 > self.def.grid_y {
            return;
        }
        for y in start.1..start.1 + size.1 {
            for x in start.0..start.0 + size.0 {
                let i = self.cell_index(x, y) as usize;
                self.cells[i] = if clear { None } else { Some(slot) };
            }
        }
        self.slots[slot].used = !clear;
    }

    /// port: WeaponRack.SetupSlot
    pub fn setup_slot(&mut self, env: &mut dyn RackEnv, slot: usize) {
        if self.slots.get(slot).is_some_and(|s| s.item_def != 0) {
            self.set_grid_cell_contents(env, slot, false);
        }
    }

    /// port: WeaponRack.ClearSlot
    pub fn clear_slot(&mut self, env: &mut dyn RackEnv, slot: usize) {
        if self.slots.get(slot).is_some_and(|s| s.used) {
            self.set_grid_cell_contents(env, slot, true);
        }
    }

    /// port: WeaponRack.ClearGridCellContentsRefs — every cell empty (allocated in `Rack::new`).
    pub fn clear_grid_cell_contents_refs(&mut self) {
        self.cells.iter_mut().for_each(|c| *c = None);
    }

    /// port: WeaponRack.Load — a slot past `Capacity` is skipped
    /// (vanilla throws there).
    /// port: WeaponRackSlot.InitFromProto
    pub fn load(&mut self, env: &mut dyn RackEnv, items: &[SavedSlot]) {
        self.clear_grid_cell_contents_refs();
        let mut used = Vec::new();
        for it in items {
            let Some(s) = usize::try_from(it.inventory_slot).ok().and_then(|i| self.slots.get_mut(i)) else { continue };
            used.push(it.inventory_slot);
            *s = Slot {
                used: s.used,
                client_item_id: it.item_id,
                client_skin: it.skin,
                item_def: if env.item_exists(it.item_id) { it.item_id } else { 0 },
                inventory_index: it.inventory_slot,
                grid_slot_index: it.grid_slot_index,
                ammo_count: it.ammo_count,
                ammo_max: it.ammo_max,
                ammo_item_id: it.ammo_id,
                ammo_def: if it.ammo_id != 0 && env.item_exists(it.ammo_id) { it.ammo_id } else { 0 },
                condition: it.condition,
                rotation: it.rotation,
                ammo_types: it.ammo_types,
                reload_time: it.reload_time,
            };
        }
        for i in 0..self.slots.len() {
            if used.contains(&(i as i32)) {
                self.setup_slot(env, i);
            } else {
                self.clear_slot(env, i);
            }
        }
    }

    /// port: WeaponRack.Save — every used slot with the item now at
    /// its inventory position (`item_at`: itemid, skin).
    /// port: WeaponRackSlot.SaveToProto
    pub fn save(&self, item_at: impl Fn(i32) -> Option<(i32, u64)>) -> Vec<SavedSlot> {
        self.slots
            .iter()
            .filter(|s| s.used)
            .map(|s| {
                let (item_id, skin) = item_at(s.inventory_index).unwrap_or((0, 0));
                SavedSlot {
                    item_id,
                    skin,
                    inventory_slot: s.inventory_index,
                    grid_slot_index: s.grid_slot_index,
                    rotation: s.rotation,
                    ammo_count: s.ammo_count,
                    ammo_max: s.ammo_max,
                    ammo_id: s.ammo_item_id,
                    condition: s.condition,
                    ammo_types: s.ammo_types,
                    reload_time: s.reload_time,
                }
            })
            .collect()
    }
}

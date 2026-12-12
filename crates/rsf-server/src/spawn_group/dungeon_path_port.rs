//! `ProceduralDynamicDungeon` grid connectivity and index helpers over dungeon_port's `Dungeon`.
//! Breadth pass: unwired.

use super::dungeon_port::{Dungeon, get_grid_index, get_grid_state};

/// port: ProceduralDynamicDungeon.GetEntranceIndex — cell (3, 0).
#[crate::probe::hit]
pub fn get_entrance_index(d: &Dungeon) -> i32 {
    get_grid_index(d, 3, 0)
}

/// port: ProceduralDynamicDungeon.IsEntrance
#[crate::probe::hit]
pub fn is_entrance(d: &Dungeon, x: i32, y: i32) -> bool {
    get_grid_index(d, x, y) == get_entrance_index(d)
}

/// port: ProceduralDynamicDungeon.CanSeeEntrance — flood fill over open cells; all four
/// neighbours are visited (up, down, left, right) before the result.
#[crate::probe::hit]
pub fn can_see_entrance(d: &Dungeon, x: i32, y: i32, checked: &mut Vec<i32>) -> bool {
    let i = get_grid_index(d, x, y);
    if checked.contains(&i) {
        return false;
    }
    checked.push(i);
    if !get_grid_state(d, x, y) {
        return false;
    }
    if is_entrance(d, x, y) {
        return true;
    }
    let up = can_see_entrance(d, x, y + 1, checked);
    let down = can_see_entrance(d, x, y - 1, checked);
    let left = can_see_entrance(d, x - 1, y, checked);
    let right = can_see_entrance(d, x + 1, y, checked);
    up || right || left || down
}

/// port: ProceduralDynamicDungeon.HasPathToEntrance
#[crate::probe::hit]
pub fn has_path_to_entrance(d: &Dungeon, x: i32, y: i32) -> bool {
    can_see_entrance(d, x, y, &mut Vec::new())
}

/// port: ProceduralDynamicDungeon.CanFindEntrance — always true (its neighbour reads are unused).
#[crate::probe::hit]
pub fn can_find_entrance() -> bool {
    true
}

/// port: ProceduralDynamicDungeon.SetGridState — TODO(exact): an out-of-range index throws in vanilla; skipped here.
#[crate::probe::hit]
pub fn set_grid_state(d: &mut Dungeon, x: i32, y: i32, state: bool) {
    if let Some(c) = usize::try_from(get_grid_index(d, x, y)).ok().and_then(|i| d.grid.get_mut(i)) {
        *c = state;
    }
}

/// port: ProceduralDynamicDungeon.GetGridX
#[crate::probe::hit]
pub fn get_grid_x(d: &Dungeon, index: i32) -> i32 {
    index % d.grid_resolution
}

/// port: ProceduralDynamicDungeon.GetGridY
#[crate::probe::hit]
pub fn get_grid_y(d: &Dungeon, index: i32) -> i32 {
    crate::math::mathf::floor_to_int(index as f32 / d.grid_resolution as f32)
}

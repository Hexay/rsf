//! A zone's `AIInformationGrid` as vanilla's Init built it (truth npcs.json `grid`, NpcDump.cs):
//! cells z-major, each cell's HashSet items in insertion order. Dynamic (dwelling) points never
//! enter it. A zone with a grid answers every range query from it (`AI.usegrid`), so its pickers
//! see points in cell order, not `movePointArray` order.

use rsf_npc::zone_grid::{Cell, Grid, MAX_POINTS};
use serde_json::Value;

/// `grid` → cells over the zone's json point lists (`cover_index` maps a json cover index to the
/// kept list's; -1 or dropped entries are skipped).
pub(super) fn parse(z: &Value, move_count: usize, cover_index: &[Option<usize>]) -> Option<Grid> {
    let g = z.get("grid").filter(|g| !g.is_null())?;
    let int = |k: &str| g.get(k).and_then(Value::as_i64).map(|x| x as i32);
    let (cell_size, x_count, z_count) = (int("cellSize")?, int("xCellCount")?, int("zCellCount")?);
    let o = g.get("origin")?;
    let c = |k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let idx = |c: &Value, k: &str| -> Vec<i64> { c.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).collect() };
    let cells = g.get("cells")?.as_array()?;
    if cells.len() != (x_count.max(0) * z_count.max(0)) as usize {
        tracing::warn!("npcs.json zone grid: {} cells, {x_count}×{z_count} expected", cells.len());
        return None;
    }
    let cells = cells
        .iter()
        .enumerate()
        .map(|(n, cell)| Cell {
            x: n as i32 % x_count,
            z: n as i32 / x_count,
            move_points: idx(cell, "moves").into_iter().filter_map(|i| usize::try_from(i).ok().filter(|&i| i < move_count)).collect(),
            cover_points: idx(cell, "covers").into_iter().filter_map(|i| usize::try_from(i).ok().and_then(|i| cover_index.get(i).copied().flatten())).collect(),
        })
        .collect();
    Some(Grid { cell_size, origin: [c("x"), c("y"), c("z")], x_count, z_count, cells, move_results: vec![None; MAX_POINTS], cover_results: vec![None; MAX_POINTS] })
}

/// Replaces a zone's picker, keeping the grid's result buffers (never cleared in vanilla; they
/// only hold grid points, whose picker indices a dwelling's points never shift).
pub(super) fn repick(slot: &mut rsf_npc::zone::Zone, mut new: rsf_npc::zone::Zone) {
    if let (Some(old), Some(g)) = (slot.grid.take(), new.grid.as_mut()) {
        g.move_results = old.move_results;
        g.cover_results = old.cover_results;
    }
    *slot = new;
}

/// Index of each kept entry in the kept-only list.
pub(super) fn compact(keep: impl Iterator<Item = bool>) -> Vec<Option<usize>> {
    let mut n = 0;
    keep.map(|k| {
        let i = k.then_some(n);
        n += usize::from(k);
        i
    })
    .collect()
}

/// The grid over the picker's lists: data indices → picker indices (gone points dropped).
pub(super) fn for_picker(g: &Grid, moves: &[Option<usize>], covers: &[Option<usize>]) -> Grid {
    let map = |list: &[usize], to: &[Option<usize>]| list.iter().filter_map(|&i| to.get(i).copied().flatten()).collect();
    let cells = g.cells.iter().map(|c| Cell { x: c.x, z: c.z, move_points: map(&c.move_points, moves), cover_points: map(&c.cover_points, covers) }).collect();
    Grid { cells, ..g.clone() }
}

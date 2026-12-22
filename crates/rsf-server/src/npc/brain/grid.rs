//! A zone's `AIInformationGrid` (`rsf_npc::zone_grid`, built by world_zones.rs) for the pickers.
//! Dynamic (dwelling) points never enter it. A zone with a grid answers every range query from it
//! (`AI.usegrid`), so its pickers see points in cell order, not `movePointArray` order.

use rsf_npc::zone_grid::{Cell, Grid};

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

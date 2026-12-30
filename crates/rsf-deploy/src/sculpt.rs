//! A sculpture's voxels (`QuantizedFloatData3DArray`): one byte a cell, x then y then z, 0 inside the block and
//! 255 outside.

/// `SDFSet.iso`: solid at or below it.
pub(crate) const ISO: u8 = 128;

/// The uncarved block, what `BaseSculpture.ResetSet` leaves: its box has twice the grid's size, so every cell is solid
/// (`CalculateDistanceFieldJob`) until `CleanupIslandsJob` and `ClearBoundariesJob` empty the six outer faces.
pub fn full_block(grid: [usize; 3]) -> Vec<u8> {
    let mut cells = vec![0; grid.iter().product()];
    clear_boundaries(&mut cells, grid);
    cells
}

/// port: ClearBoundariesJob.Execute
pub(crate) fn clear_boundaries(cells: &mut [u8], [w, h, d]: [usize; 3]) {
    let edge = |i: usize, n: usize| i == 0 || i + 1 == n;
    for (i, cell) in cells.iter_mut().enumerate() {
        if edge(i % w, w) || edge(i / w % h, h) || edge(i / (w * h), d) {
            *cell = 255;
        }
    }
}

/// port: SDFSet.GetMaxYLayer — the highest layer with a solid cell, 0 without one (`FindMaxYLayerJob`).
pub fn max_y_layer(cells: &[u8], [w, h, _]: [usize; 3]) -> usize {
    let solid = |y: usize| cells.chunks_exact(w * h).any(|slab| slab[y * w..(y + 1) * w].iter().any(|&c| c <= ISO));
    (1..h).rev().find(|&y| solid(y)).unwrap_or(0)
}

//! A sculpture's voxels (`QuantizedFloatData3DArray`): one byte a cell, x then y then z, 0 inside the block and
//! 255 outside.

/// `SDFSet.iso`: solid at or below it.
const ISO: u8 = 128;

/// The uncarved block, what `BaseSculpture.ResetSet` leaves: its box has twice the grid's size, so every cell is solid
/// (`CalculateDistanceFieldJob`) until `CleanupIslandsJob` and `ClearBoundariesJob` empty the six outer faces.
pub fn full_block([w, h, d]: [usize; 3]) -> Vec<u8> {
    let edge = |i: usize, n: usize| i == 0 || i + 1 == n;
    let mut cells = Vec::with_capacity(w * h * d);
    for z in 0..d {
        for y in 0..h {
            cells.extend((0..w).map(|x| if edge(x, w) || edge(y, h) || edge(z, d) { 255 } else { 0 }));
        }
    }
    cells
}

/// port: SDFSet.GetMaxYLayer — the highest layer with a solid cell, 0 without one (`FindMaxYLayerJob`).
pub fn max_y_layer(cells: &[u8], [w, h, _]: [usize; 3]) -> usize {
    let solid = |y: usize| cells.chunks_exact(w * h).any(|slab| slab[y * w..(y + 1) * w].iter().any(|&c| c <= ISO));
    (1..h).rev().find(|&y| solid(y)).unwrap_or(0)
}

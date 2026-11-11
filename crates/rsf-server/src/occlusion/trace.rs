//! The line-of-sight walk over the sub-grid (`ServerOcclusionJobs.Algorithm.Trace`): a 3D
//! Bresenham line from one cell towards the other; a blocked cell on it still passes when some
//! side of it is open.

use super::grid::{Cell, Grid};

/// The `antihack.server_occlusion_*` thresholds the walk reads.
#[derive(Debug, Clone, Copy)]
pub struct TraceLimits {
    pub blocked_grid_threshold: i32,
    pub neighbour_threshold: i32,
    pub use_neighbour_thresholds: bool,
}

/// port: ServerOcclusionJobs.Algorithm.Trace — true when the path is blocked. `to` itself is
/// never tested, `from` is.
#[crate::probe::hit]
pub fn trace(grid: &Grid, from: Cell, to: Cell, limits: TraceLimits) -> bool {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let a = d.map(i32::abs);
    let s = d.map(|v| if v >= 0 { 1 } else { -1 });
    // Major axis first, then the two minor axes in vanilla's order for that case.
    let (major, m1, m2) = if a[0] >= a[1] && a[0] >= a[2] {
        (0, 1, 2)
    } else if a[1] >= a[0] && a[1] >= a[2] {
        (1, 0, 2)
    } else {
        (2, 1, 0)
    };
    let mut p = from;
    let mut e1 = 2 * a[m1] - a[major];
    let mut e2 = 2 * a[m2] - a[major];
    let (mut blocked, mut checked) = (0, 0);
    for _ in 0..a[major] {
        if !passable(grid, p, s, &mut checked, limits) {
            blocked += 1;
            if blocked > limits.blocked_grid_threshold {
                return true;
            }
        }
        if e1 > 0 {
            p[m1] += s[m1];
            e1 -= 2 * a[major];
        }
        if e2 > 0 {
            p[m2] += s[m2];
            e2 -= 2 * a[major];
        }
        e1 += 2 * a[m1];
        e2 += 2 * a[m2];
        p[major] += s[major];
    }
    false
}

/// port: ServerOcclusionJobs.Algorithm.AddToGridArea
#[crate::probe::hit]
fn passable(grid: &Grid, cell: Cell, dir: [i32; 3], checked: &mut i32, l: TraceLimits) -> bool {
    if !grid.is_blocked(cell) {
        return true;
    }
    if l.use_neighbour_thresholds {
        *checked += 1;
        if *checked > l.neighbour_threshold {
            return false;
        }
    }
    !neighbour_blocked_three_axis(grid, cell, dir)
}

/// port: ServerOcclusionJobs.Algorithm.NeighbourBlockedThreeAxis — AddNeighbours' only reachable
/// case: the step signs are ±1, never 0, so the one- and two-axis variants are dead code.
#[crate::probe::hit]
fn neighbour_blocked_three_axis(grid: &Grid, c: Cell, [x, y, z]: [i32; 3]) -> bool {
    let [cx, cy, cz] = c;
    [
        [[cx - x, cy, cz], [cx - x, cy, cz + z], [cx, cy, cz + z]],
        [[cx, cy, cz - z], [cx + x, cy, cz - z], [cx + x, cy, cz]],
        [[cx - x, cy, cz - z], [cx - x, cy + y, cz - z], [cx, cy + y, cz]],
        [[cx, cy - y, cz], [cx + x, cy - y, cz + z], [cx + x, cy, cz + z]],
    ]
    .iter()
    .all(|three| three.iter().any(|&p| grid.is_blocked(p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: TraceLimits = TraceLimits {
        blocked_grid_threshold: 0,
        neighbour_threshold: 2,
        use_neighbour_thresholds: false,
    };

    #[test]
    fn open_grid_never_blocks() {
        let g = Grid::empty(1000);
        assert!(!trace(&g, [10, 50, 10], [200, 60, 300], L));
    }

    #[test]
    fn solid_wall_blocks_both_ways() {
        let mut g = Grid::empty(1000);
        for y in 40..60 {
            for z in 0..40 {
                g.set_blocked([20, y, z]);
            }
        }
        assert!(trace(&g, [10, 50, 20], [30, 50, 20], L));
        assert!(trace(&g, [30, 50, 20], [10, 50, 20], L));
        // Over the top of the wall.
        assert!(!trace(&g, [10, 70, 20], [30, 70, 20], L));
    }

    #[test]
    fn single_blocked_cell_with_open_sides_passes() {
        let mut g = Grid::empty(1000);
        g.set_blocked([20, 50, 20]);
        assert!(!trace(&g, [10, 50, 20], [30, 50, 20], L));
        let strict = TraceLimits { use_neighbour_thresholds: true, neighbour_threshold: 0, ..L };
        assert!(trace(&g, [10, 50, 20], [30, 50, 20], strict));
    }
}

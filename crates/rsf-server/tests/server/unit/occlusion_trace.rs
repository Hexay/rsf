use rsf_server::occlusion::trace::*;
use rsf_server::occlusion::grid::Grid;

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

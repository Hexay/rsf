use super::*;
use crate::math::v3;

const DIRECTIONS: [Vec3; 6] = [v3(0.9, 0.3, -0.2), v3(-0.9, 0.3, -0.2), v3(0.1, 0.8, 0.3), v3(0.1, -0.8, 0.3), v3(-0.2, 0.1, 0.7), v3(-0.2, 0.1, -0.7)];

/// Corners on the axes, each the neighbour of all but the one across; every climb starts at the first.
fn octahedron(tables: bool) -> Cooked {
    let vertices = vec![v3(1.0, 0.0, 0.0), v3(-1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, 0.0, -1.0)];
    let adjacent = (0..6u8).flat_map(|v| (0..6u8).filter(move |n| n / 2 != v / 2)).collect();
    let tables = tables.then(|| Tables { subdiv: 2, samples: vec![0; 24], valencies: (0..6).map(|v| (4, v * 4)).collect(), adjacent });
    Cooked { vertices, extents: Vec3::ONE, tables }
}

#[test]
fn climbing_ends_where_searching_does() {
    let (climbed, searched) = (octahedron(true), octahedron(false));
    for d in DIRECTIONS {
        assert_eq!(climbed.furthest(d), searched.furthest(d), "{d:?}");
    }
    assert_eq!(searched.furthest(DIRECTIONS[1]), v3(-1.0, 0.0, 0.0));
}

#[test]
fn a_climb_starts_at_its_directions_cube_map_cell() {
    assert_eq!(nearest_offset(v3(1.0, 0.9, -0.9), 2), 2, "+x, high y, low z");
    assert_eq!(nearest_offset(v3(-0.2, -1.0, 0.9), 2), 3 * 4 + 2, "-y, high z, low x");
    assert_eq!(nearest_offset(v3(0.9, 0.9, 1.0), 2), 4 * 4 + 3, "+z");
    assert_eq!(nearest_offset(v3(1.0, 1.0, 0.0), 3), 2 * 3 + 1, "a tie goes to x");
}

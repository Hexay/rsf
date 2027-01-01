//! `DistanceField` on a straight coast; against vanilla's own maps by bits: rsf-server's tests/shore_map.rs.

use rsf_unity::distance_field::{closest_power_of_two, generate, generate_vectors};

#[test]
fn closest_power_of_two_matches_unity() {
    assert_eq!([1025, 2049, 3000, 3100].map(closest_power_of_two), [1024, 2048, 2048, 4096]);
}

#[test]
fn a_half_plane_coast_gives_signed_distance_and_points_to_shore() {
    let n = 64;
    let land: Vec<bool> = (0..n * n).map(|i| i % n >= 32).collect();
    let d = generate(n, &land);
    assert_eq!([32, 22, 40].map(|x| d[10 * n + x]), [0.0, 10.0, -8.0], "sea positive, land negative");
    let [x, z, distance, _] = generate_vectors(n, &d, 1)[30 * n + 20];
    assert!(x > 0.99 && z.abs() < 0.01 && distance == 12.0, "at sea the shore is towards +x: {x} {z} {distance}");
}

use rsf_physics::v3;

#[test]
fn parses_bits() {
    let v = serde_json::json!({"safeZones": [{"center": ["3f800000", "40000000", "c0400000"], "radius": "42c80000"}]});
    let z = rsf_server::world::safe_zones::parse(&v);
    assert_eq!(z.len(), 1);
    assert_eq!((z[0].center.x, z[0].center.y, z[0].center.z, z[0].radius), (1.0, 2.0, -3.0, 100.0));
    assert_eq!(z[0].shape, rsf_server::world::safe_zones::Shape::Sphere(100.0));
}

#[test]
fn height_checks() {
    let v = serde_json::json!({"safeZones": [{"center": ["0", "0", "0"], "radius": "42c80000"}]});
    let z = rsf_server::world::safe_zones::parse(&v)[0];
    assert!(z.passes_height_checks(v3(0.0, -19.0, 0.0)));
    assert!(!z.passes_height_checks(v3(0.0, -21.0, 0.0)));
    assert!(z.passes_height_checks(v3(0.0, 500.0, 0.0)));
}

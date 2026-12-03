use rsf_physics::v3;
use rsf_server::truth::triggers::MonumentTriggers;
use rsf_server::world::safe_zones::{SafeZone, Shape, parse};

const PATH: &str = "m/village.prefab/SafeZone";

fn monuments() -> MonumentTriggers {
    MonumentTriggers::from_json(r#"{"failed":[],"prefabs":[{"prefabID":9,"path":"m/village.prefab","triggers":[
        {"$type":"TriggerSafeZone","$path":"SafeZone","$interestLayers":163840,"$colliders":[]}]}]}"#)
    .unwrap()
}

fn one(center: [&str; 3]) -> SafeZone {
    let v = serde_json::json!({"safeZones": [{"$path": PATH, "center": center, "radius": "42c80000"}]});
    let z = parse(&v, &monuments()).unwrap();
    assert_eq!(z.len(), 1);
    z[0]
}

#[test]
fn parses_bits() {
    let z = one(["3f800000", "40000000", "c0400000"]);
    assert_eq!((z.center.x, z.center.y, z.center.z, z.radius), (1.0, 2.0, -3.0, 100.0));
    assert_eq!(z.shape, Shape::Sphere(100.0));
    assert_eq!(z.interest_layers, 163_840);
}

#[test]
fn zone_without_monument_record_fails() {
    let v = serde_json::json!({"safeZones": [{"$path": "m/other.prefab/SafeZone", "center": ["0", "0", "0"], "radius": "0"}]});
    assert!(parse(&v, &monuments()).unwrap_err().contains("m/other.prefab/SafeZone"));
}

#[test]
fn height_checks() {
    let z = one(["0", "0", "0"]);
    assert!(z.passes_height_checks(v3(0.0, -19.0, 0.0)));
    assert!(!z.passes_height_checks(v3(0.0, -21.0, 0.0)));
    assert!(z.passes_height_checks(v3(0.0, 500.0, 0.0)));
}

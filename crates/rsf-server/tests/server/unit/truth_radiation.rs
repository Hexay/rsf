use rsf_server::truth::radiation::*;
use serde_json::Value;

#[test]
fn radtown_sphere_scales_by_its_local_scale() {
    let v: Value = serde_json::from_str(
        r#"{"scene": [{"$root": "assets/bundled/prefabs/autospawn/monument/medium/radtown_small_3.prefab",
            "$fullPath": "radtown/RadiationSphere (14)", "$active": true, "$enabled": true, "$interestLayers": 131072,
            "$colliders": [{"$type": "SphereCollider", "radius": 0.5}], "$localScale": {"x": 120.5, "y": 120.5, "z": 120.5},
            "$rootLocalPosition": {"x": 1.0, "y": 2.0, "z": 3.0}, "$rootLocalRotation": {"x": 0, "y": 0, "z": 0, "w": 1},
            "radiationTier": "MINIMAL", "RadiationAmountOverride": 0.0, "falloff": 0.2, "IncreaseDamageNearCenter": true},
           {"$root": "cargoshiptest", "$fullPath": "c/r", "$active": true, "$enabled": true}]}"#,
    )
    .unwrap();
    let m = parse(&v);
    assert_eq!(m.len(), 1);
    let r = &m["assets/bundled/prefabs/autospawn/monument/medium/radtown_small_3.prefab"][0];
    assert_eq!((r.amount, r.shape, r.position), (2.0, Shape::Sphere(60.25), [1.0, 2.0, 3.0]));
}

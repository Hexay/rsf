use crate::truth::weapon::WeaponPrefab;

#[test]
fn rocket_fire_fields() {
    let v = serde_json::json!({"createOnExplode": "assets/bundled/prefabs/fireball.prefab", "numToCreate": 10.0,
        "minVelocity": 2.0, "maxVelocity": 6.0, "spreadAngle": 90.0, "forceUpForExplosion": false,
        "velocityCurve": [[0.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]]});
    let chain = ["FlameExplosive", "TimedExplosive"].map(String::from);
    let f = WeaponPrefab::parse(&v, &chain).explosive.and_then(|x| x.flame).unwrap();
    assert_eq!((f.num_to_create, f.velocity, f.spread_angle, f.force_up), (10.0, (2.0, 6.0), 90.0, false));
    assert_eq!(f.create_on_explode.as_deref(), Some("assets/bundled/prefabs/fireball.prefab"));
    assert_eq!(f.spread_curve.len(), 2, "an absent curve is the C# initializer's flat 1");
}

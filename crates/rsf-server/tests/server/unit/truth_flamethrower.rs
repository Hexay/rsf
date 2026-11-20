use rsf_server::truth::flamethrower::*;
use serde_json::Value;

#[test]
fn flamethrower_fields() {
    let v: Value = serde_json::from_str(
        r#"{"maxAmmo": 100, "ammo": 50, "fuelPerSec": 10.0, "flameRange": 8.0, "flameRadius": 1.0,
            "damagePerSec": [{"amount": 34.0, "type": "Heat"}], "playerDamageMultiplier": 2.0,
            "reloadDuration": 3.5, "fuelType": "item:lowgradefuel",
            "fireballPrefab": "assets/prefabs/weapons/flamethrower/flamethrower_fireball.prefab"}"#,
    )
    .unwrap();
    let f = parse(&v, &["FlameThrower".into()]).unwrap();
    assert_eq!((f.max_ammo, f.ammo, f.fuel_type.as_str()), (100, 50, "lowgradefuel"));
    assert_eq!(f.damage_per_sec, vec![(5, 34.0)]);
    assert!(parse(&v, &["BaseProjectile".into()]).is_none());
}

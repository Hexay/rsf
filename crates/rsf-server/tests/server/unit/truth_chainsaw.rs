use serde_json::Value;

use rsf_server::truth::chainsaw::*;

#[test]
fn chainsaw_fields() {
    let v: Value = serde_json::from_str(
        r#"{"maxAmmo": 50, "ammo": 0, "fuelPerSec": 0.25, "reloadDuration": 4.5,
            "engineStartChance": 1.0, "fuelType": "item:lowgradefuel"}"#,
    )
    .unwrap();
    let f = parse(&v, &["Chainsaw".into(), "BaseMelee".into()]).unwrap();
    assert_eq!((f.max_ammo, f.ammo, f.fuel_type.as_str()), (50, 0, "lowgradefuel"));
    assert_eq!((f.fuel_per_sec, f.reload_duration, f.engine_start_chance), (0.25, 4.5, 1.0));
    assert!(parse(&v, &["BaseMelee".into()]).is_none());
}

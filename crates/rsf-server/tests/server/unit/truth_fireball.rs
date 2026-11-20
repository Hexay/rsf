use rsf_server::truth::fireball::*;
use serde_json::Value;

#[test]
fn fireball_small_heats_three_quarters_a_tick() {
    let v: Value = serde_json::from_str(
        r#"{"AttackLayers": 1084427009, "canMerge": false, "damagePerSecond": 2.5, "ignoreNPC": false,
            "lifeTimeMax": 30.0, "lifeTimeMin": 20.0, "radius": 0.5, "spreadSubEntity": null,
            "tickRate": 0.3, "waterToExtinguish": 10}"#,
    )
    .unwrap();
    let f = parse(&v, &["FireBall".into(), "BaseEntity".into()]).unwrap();
    assert_eq!((f.life_time, f.radius, f.water_to_extinguish, f.attack_layers), ((20.0, 30.0), 0.5, 10, 1_084_427_009));
    assert!((f.damage_per_second * f.tick_rate - 0.75).abs() < 1e-6);
    assert!(parse(&v, &["BaseEntity".into()]).is_none());
}

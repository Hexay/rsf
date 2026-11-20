use rsf_server::truth::projectile_mods::*;
use serde_json::{Map, Value};

/// items.json's `ammo.rifle.explosive` components, trimmed.
const EXPLOSIVE: &str = r#"[
    {"$type": "ItemModProjectileRadialDamage", "damage": {"amount": 5.0, "type": "Explosion"},
     "effect": null, "ignoreHitObject": false, "onlyDoors": false, "radius": 1.5},
    {"$type": "ItemModProjectileSpawn", "ammoType": "RIFLE_556MM",
     "createOnImpact": "assets/bundled/prefabs/fireball_small.prefab", "createOnImpactChance": 0.05,
     "mods": ["ItemModProjectileRadialDamage:ammo_rifle_explosive.item"], "numToCreateChances": 1,
     "spreadAngle": 0.0, "spreadVelocityMax": 3.0, "spreadVelocityMin": 1.0}
]"#;

#[test]
fn explosive_rifle_ammo_is_a_projectile_with_radial_damage_and_an_impact_spawn() {
    let comps: Vec<Map<String, Value>> = serde_json::from_str(EXPLOSIVE).unwrap();
    let c = projectile_component(&comps).expect("ItemModProjectileSpawn is an ItemModProjectile");
    let spawn = impact_spawn(c).unwrap();
    assert_eq!((spawn.prefab.as_str(), spawn.chance, spawn.chances), ("assets/bundled/prefabs/fireball_small.prefab", 0.05, 1));
    let r = radial(&comps, c);
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].radius, r[0].damage.1, r[0].ignore_hit_object, r[0].effect.clone()), (1.5, 5.0, false, None));
}

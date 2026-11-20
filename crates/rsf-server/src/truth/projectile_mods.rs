//! What an ammo item does where its projectile lands (`ItemModProjectile.ServerProjectileHit`):
//! `ItemModProjectileSpawn`'s impact spawn and the `mods` (`ItemModProjectileRadialDamage`), from
//! items.json components.

use serde_json::{Map, Value};

use super::fields::damage_type;

/// `ItemModProjectileSpawn`'s impact spawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImpactSpawn {
    pub prefab: String,
    pub chance: f32,
    pub chances: i32,
    pub spread_angle: f32,
    pub velocity: (f32, f32),
}

/// `ItemModProjectileRadialDamage`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RadialDamage {
    pub radius: f32,
    /// `Rust.DamageType` index and amount.
    pub damage: (usize, f32),
    pub effect: Option<String>,
    pub ignore_hit_object: bool,
    pub only_doors: bool,
}

fn kind(c: &Map<String, Value>) -> &str {
    c.get("$type").and_then(Value::as_str).unwrap_or_default()
}

fn f(c: &Map<String, Value>, key: &str, default: f32) -> f32 {
    c.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

fn s(c: &Map<String, Value>, key: &str) -> Option<String> {
    c.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The item's `ItemModProjectile` component, including the `ItemModProjectileSpawn` subclass
/// (`GetComponent<ItemModProjectile>`).
pub fn projectile_component(components: &[Map<String, Value>]) -> Option<&Map<String, Value>> {
    components
        .iter()
        .find(|c| matches!(kind(c), "ItemModProjectile" | "ItemModProjectileSpawn"))
}

pub fn impact_spawn(c: &Map<String, Value>) -> Option<ImpactSpawn> {
    if kind(c) != "ItemModProjectileSpawn" {
        return None;
    }
    Some(ImpactSpawn {
        prefab: s(c, "createOnImpact")?,
        chance: f(c, "createOnImpactChance", 0.0),
        chances: f(c, "numToCreateChances", 1.0) as i32,
        spread_angle: f(c, "spreadAngle", 30.0),
        velocity: (f(c, "spreadVelocityMin", 1.0), f(c, "spreadVelocityMax", 3.0)),
    })
}

/// The `mods` this projectile component names (`"<Type>:<object>"`) that are radial damage.
pub fn radial(components: &[Map<String, Value>], c: &Map<String, Value>) -> Vec<RadialDamage> {
    let names: Vec<&str> = c
        .get("mods")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    names
        .iter()
        .filter(|n| n.starts_with("ItemModProjectileRadialDamage:"))
        .filter_map(|_| components.iter().find(|m| kind(m) == "ItemModProjectileRadialDamage"))
        .filter_map(|m| {
            let d = m.get("damage")?.as_object()?;
            Some(RadialDamage {
                radius: f(m, "radius", 0.5),
                damage: (
                    damage_type(d.get("type")?.as_str()?)?,
                    f(d, "amount", 0.0),
                ),
                effect: s(m, "effect"),
                ignore_hit_object: m.get("ignoreHitObject").and_then(Value::as_bool).unwrap_or(true),
                only_doors: m.get("onlyDoors").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect()
}

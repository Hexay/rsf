//! The thrown and explosive weapon fields of entities.json: `ThrownWeapon` (satchel, C4,
//! grenades), the throwing half of `BaseMelee`, and `TimedExplosive` / `DudTimedExplosive` on
//! the deployed prefabs. Absent fields take the C# field initializer's value.

use serde_json::Value;

use super::fields::{damage_type, ref_name};

/// `ThrownWeapon` + `AttackEntity` fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThrownFields {
    pub prefab_to_throw: Option<String>,
    pub max_throw_velocity: f32,
    pub tumble_velocity: f32,
    pub override_angle: [f32; 3],
    pub can_stick: bool,
    pub can_throw_underwater: bool,
    pub can_throw_from_helicopter: bool,
    pub repeat_delay: f32,
    pub deploy_delay: f32,
}

/// `BaseMelee`'s throwing fields and `deployableDamageOverrides`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeleeThrowFields {
    pub can_throw_as_projectile: bool,
    pub can_throw_as_entity: bool,
    pub throw_full_stack: bool,
    pub deployable_damage_overrides: Vec<(usize, f32)>,
    pub can_ai_hear_it: bool,
}

/// `TimedExplosive` (+ `DudTimedExplosive`) fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExplosiveFields {
    pub timer_min: f32,
    pub timer_max: f32,
    pub min_explosion_radius: f32,
    pub explosion_radius: f32,
    pub explode_on_contact: bool,
    pub can_stick: bool,
    pub only_damage_parent: bool,
    /// `explosionOffsetMode == Local`.
    pub offset_local: bool,
    pub explosion_effect_offset: [f32; 3],
    pub explosion_matches_normal: bool,
    pub explosion_uses_forward: bool,
    pub explosion_matches_orientation: bool,
    pub explosion_effect: Option<String>,
    pub underwater_effect: Option<String>,
    pub watersurface_effect: Option<String>,
    /// `watersurfaceExplosionDepth`: the overall depth it needs, the depth it still shows at.
    pub watersurface_depth: [f32; 2],
    pub stick_effect: Option<String>,
    pub bounce_effect: Option<String>,
    pub damage_types: Vec<(usize, f32)>,
    pub player_damage: Vec<(usize, f32)>,
    pub splash_wallpaper_through_walls: bool,
    /// `SeismicSensor.Notify`'s level.
    pub vibration_level: i32,
    /// `DudTimedExplosive`: `dudChance`, `fizzleEffect`, `itemToGive` (shortname).
    pub dud: Option<DudFields>,
    pub flame: Option<FlameFields>,
    pub consts: ExplosiveConsts,
}

/// `TimedExplosive` prefab fields ours only reads back for vectors (watch::explosive).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ExplosiveConsts {
    pub ignore_ai: bool,
    pub blind_ai: bool,
    pub ai_blind_duration: f32,
    pub ai_blind_range: f32,
    pub matches_velocity: bool,
    pub matches_inverse_velocity: bool,
    pub underwater_explosion_depth: f32,
    pub water_causes_explosion: bool,
}

/// `FlameExplosive` fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlameFields {
    pub create_on_explode: Option<String>,
    pub block_create_underwater: bool,
    pub num_to_create: f32,
    pub velocity: (f32, f32),
    pub spread_angle: f32,
    pub force_up: bool,
    /// AnimationCurve keys `[time, value, inTangent, outTangent]`.
    pub velocity_curve: Vec<[f32; 4]>,
    pub spread_curve: Vec<[f32; 4]>,
}

pub(super) fn curve(v: &Value, key: &str) -> Vec<[f32; 4]> {
    let k = |x: &Value, i: usize| x.get(i).and_then(Value::as_f64).map_or(0.0, |n| n as f32);
    match v.get(key).and_then(Value::as_array) {
        Some(a) => a.iter().map(|x| [k(x, 0), k(x, 1), k(x, 2), k(x, 3)]).collect(),
        None => vec![[0.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]],
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DudFields {
    pub dud_chance: f32,
    pub fizzle_effect: Option<String>,
    pub item_to_give: Option<String>,
    /// `becomeDudInWater`
    pub in_water: bool,
}

/// What a weapon-related prefab declares; every block `None` for other prefabs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeaponPrefab {
    pub thrown: Option<ThrownFields>,
    pub melee_throw: Option<MeleeThrowFields>,
    pub explosive: Option<ExplosiveFields>,
    /// `BaseLauncher.initialSpeedMultiplier`.
    pub launcher_speed_multiplier: Option<f32>,
    pub vessel: Option<VesselFields>,
    /// `WaterBall.waterExplosion`.
    pub water_explosion: Option<String>,
    pub liquid: Option<super::liquid_weapon::LiquidWeaponFields>,
    pub weapon_mod: Option<ModFields>,
}

/// `ProjectileWeaponMod.Modifier`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Modifier {
    pub enabled: bool,
    pub offset: f32,
    pub scalar: f32,
}

/// `ProjectileWeaponMod` fields (only the ones a port reads).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ModFields {
    pub needs_on_for_effects: bool,
    pub is_light: bool,
    pub is_silencer: bool,
    pub allow_pings: bool,
    pub sight_aim_cone: Modifier,
    pub projectile_damage: Modifier,
    pub projectile_distance: Modifier,
    pub repeat_delay: Modifier,
    pub magazine_capacity: Modifier,
    pub condition_loss_multiplier: f32,
    pub burst_count: i64,
}

fn modifier(v: &Value, key: &str) -> Modifier {
    let m = v.get(key).unwrap_or(&Value::Null);
    Modifier { enabled: b(m, "enabled", false), offset: f(m, "offset", 0.0), scalar: f(m, "scalar", 1.0) }
}

/// `BaseLiquidVessel` fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VesselFields {
    pub thrown_water_object: Option<String>,
    pub throw_effect_3p: Option<String>,
    pub throw_scale: f32,
    pub has_lid: bool,
    pub fill_ml_per_sec: f32,
    pub fill_from_world: Option<String>,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().map_or(default, |x| x as f32),
        Some(Value::String(s)) => s.parse().unwrap_or(default),
        _ => default,
    }
}

fn b(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn v3(v: &Value, key: &str) -> [f32; 3] {
    let o = v.get(key).cloned().unwrap_or(Value::Null);
    [f(&o, "x", 0.0), f(&o, "y", 0.0), f(&o, "z", 0.0)]
}

/// A `List<DamageTypeEntry>` field.
pub fn damage_list(v: &Value, key: &str) -> Vec<(usize, f32)> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|d| Some((damage_type(d.get("type")?.as_str()?)?, f(d, "amount", 0.0))))
                .collect()
        })
        .unwrap_or_default()
}

impl WeaponPrefab {
    pub fn parse(v: &Value, chain: &[String]) -> Self {
        let is = |t: &str| chain.iter().any(|c| c == t);
        let thrown = is("ThrownWeapon").then(|| ThrownFields {
            prefab_to_throw: s(v, "prefabToThrow"),
            max_throw_velocity: f(v, "maxThrowVelocity", 10.0),
            tumble_velocity: f(v, "tumbleVelocity", 0.0),
            override_angle: v3(v, "overrideAngle"),
            can_stick: b(v, "canStick", true),
            can_throw_underwater: b(v, "canThrowUnderwater", true),
            can_throw_from_helicopter: b(v, "canThrowFromHelicopter", true),
            repeat_delay: f(v, "repeatDelay", 0.5),
            deploy_delay: f(v, "deployDelay", 1.0),
        });
        let melee_throw = is("BaseMelee").then(|| MeleeThrowFields {
            can_throw_as_projectile: b(v, "canThrowAsProjectile", false),
            can_throw_as_entity: b(v, "canThrowAsEntity", false),
            throw_full_stack: b(v, "ThrowFullStack", true),
            deployable_damage_overrides: damage_list(v, "deployableDamageOverrides"),
            can_ai_hear_it: b(v, "canAiHearIt", false),
        });
        let dud = is("DudTimedExplosive").then(|| DudFields {
            dud_chance: f(v, "dudChance", 0.4),
            fizzle_effect: s(v, "fizzleEffect"),
            item_to_give: s(v, "itemToGive").map(|r| ref_name(&r).to_owned()),
            in_water: b(v, "becomeDudInWater", false),
        });
        let explosive = is("TimedExplosive").then(|| ExplosiveFields {
            timer_min: f(v, "timerAmountMin", 10.0),
            timer_max: f(v, "timerAmountMax", 20.0),
            min_explosion_radius: f(v, "minExplosionRadius", 0.0),
            explosion_radius: f(v, "explosionRadius", 10.0),
            explode_on_contact: b(v, "explodeOnContact", false),
            can_stick: b(v, "canStick", false),
            only_damage_parent: b(v, "onlyDamageParent", false),
            offset_local: s(v, "explosionOffsetMode").is_none_or(|m| m == "Local"),
            explosion_effect_offset: v3(v, "explosionEffectOffset"),
            explosion_matches_normal: b(v, "explosionMatchesNormal", false),
            explosion_uses_forward: b(v, "explosionUsesForward", false),
            explosion_matches_orientation: b(v, "explosionMatchesOrientation", false),
            explosion_effect: s(v, "explosionEffect"),
            underwater_effect: s(v, "underwaterExplosionEffect"),
            watersurface_effect: s(v, "watersurfaceExplosionEffect"),
            watersurface_depth: v.get("watersurfaceExplosionDepth").map_or([0.5, 10.0], |d| [f(d, "x", 0.0), f(d, "y", 0.0)]),
            stick_effect: s(v, "stickEffect"),
            bounce_effect: s(v, "bounceEffect"),
            damage_types: damage_list(v, "damageTypes"),
            player_damage: damage_list(v, "playerDamage"),
            splash_wallpaper_through_walls: b(v, "splashWallpaperThroughWalls", false),
            vibration_level: f(v, "vibrationLevel", 3.0) as i32,
            dud,
            flame: is("FlameExplosive").then(|| FlameFields {
                create_on_explode: s(v, "createOnExplode"),
                block_create_underwater: b(v, "blockCreateUnderwater", false),
                num_to_create: f(v, "numToCreate", 10.0),
                velocity: (f(v, "minVelocity", 2.0), f(v, "maxVelocity", 5.0)),
                spread_angle: f(v, "spreadAngle", 90.0),
                force_up: b(v, "forceUpForExplosion", false),
                velocity_curve: curve(v, "velocityCurve"),
                spread_curve: curve(v, "spreadCurve"),
            }),
            consts: ExplosiveConsts {
                ignore_ai: b(v, "IgnoreAI", false),
                blind_ai: b(v, "BlindAI", false),
                ai_blind_duration: f(v, "aiBlindDuration", 2.5),
                ai_blind_range: f(v, "aiBlindRange", 4.0),
                matches_velocity: b(v, "explosionMatchesVelocity", false),
                matches_inverse_velocity: b(v, "explosionMatchesInverseVelocity", false),
                underwater_explosion_depth: f(v, "underwaterExplosionDepth", 1.0),
                water_causes_explosion: b(v, "waterCausesExplosion", false),
            },
        });
        Self {
            thrown,
            melee_throw,
            explosive,
            launcher_speed_multiplier: is("BaseLauncher").then(|| f(v, "initialSpeedMultiplier", 1.0)),
            vessel: is("BaseLiquidVessel").then(|| VesselFields {
                thrown_water_object: s(v, "thrownWaterObject"),
                throw_effect_3p: s(v, "ThrowEffect3P"),
                throw_scale: f(v, "throwScale", 10.0),
                has_lid: b(v, "hasLid", false),
                fill_ml_per_sec: f(v, "fillMlPerSec", 500.0),
                fill_from_world: s(v, "fillFromWorld"),
            }),
            water_explosion: is("WaterBall").then(|| s(v, "waterExplosion")).flatten(),
            liquid: super::liquid_weapon::parse(v, chain),
            weapon_mod: is("ProjectileWeaponMod").then(|| ModFields {
                needs_on_for_effects: b(v, "needsOnForEffects", false),
                is_light: b(v, "isLight", false),
                is_silencer: b(v, "isSilencer", false),
                burst_count: v.get("burstCount").and_then(Value::as_i64).unwrap_or(-1),
                allow_pings: b(v, "allowPings", false),
                sight_aim_cone: modifier(v, "sightAimCone"),
                projectile_damage: modifier(v, "projectileDamage"),
                projectile_distance: modifier(v, "projectileDistance"),
                repeat_delay: modifier(v, "repeatDelay"),
                magazine_capacity: modifier(v, "magazineCapacity"),
                condition_loss_multiplier: f(v, "ConditionLossMultiplier", 1.0),
            }),
        }
    }
}

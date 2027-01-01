//! Projectile weapons and their ammunition: the `BaseProjectile` + `AttackEntity` fields
//! (entities.json) and an ammo item's `ItemModProjectile` with its `Projectile` prefab (items.json
//! `components` + `projectile`). Absent fields take the C# field initializer's value.

use serde_json::{Map, Value};

use super::fields::{damage_type, ref_name};

/// `BaseProjectile.Magazine` (+ its `Definition`) as the prefab serializes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MagazineDef {
    pub built_in_size: i32,
    /// `definition.ammoTypes` (`Rust.AmmoTypes` flags).
    pub ammo_types: i32,
    pub capacity: i32,
    pub contents: i32,
    /// `ammoType`'s shortname.
    pub ammo_type: Option<String>,
    pub allow_ammo_switching: bool,
    pub allow_player_reloading: bool,
}

/// `BaseProjectile` + `AttackEntity` fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeaponFields {
    pub deploy_delay: f32,
    pub repeat_delay: f32,
    pub animation_delay: f32,
    pub reload_time: f32,
    pub fractional_reload: bool,
    pub reload_start_duration: f32,
    pub reload_fraction_duration: f32,
    pub reload_end_duration: f32,
    pub send_reload_signal_from_server: bool,
    pub can_unload_ammo: bool,
    pub can_change_fire_modes: bool,
    pub is_burst_weapon: bool,
    pub default_on: bool,
    pub max_attack_effect_distance: f32,
    pub attack_fx: Option<String>,
    pub damage_scale: f32,
    pub distance_scale: f32,
    pub far_damage_scale: f32,
    pub far_distance_scale: f32,
    pub projectile_velocity_scale: f32,
    pub internal_burst_fire_rate_scale: f32,
    /// `aimCone`: the server's whole aim cone (no mods or penalties server-side).
    pub aim_cone: f32,
    pub magazine: MagazineDef,
    /// `SnowballGun.OverrideProjectile`'s shortname.
    pub override_projectile: Option<String>,
    /// `!isSemiAuto`.
    pub automatic: bool,
    pub internal_burst_aim_cone_scale: f32,
    /// `recoil`'s aimcone curve term (`recoil::aimcone_curve`); the cone is `get_aim_cone`.
    pub aimcone_curve: f32,
    /// The turret's: `usableByTurret`, `turretDamageScale`, `largeTurretWeapon`,
    /// `turretReloadDurationOverride` (-1: half the reload).
    pub usable_by_turret: bool,
    pub turret_damage_scale: f32,
    pub large_turret_weapon: bool,
    pub turret_reload_duration_override: f32,
    /// `SpinUpWeapon.spinUpTime`: set for the `ITurretNotify` guns (the minigun).
    pub spin_up_time: Option<f32>,
    /// `SpinUpWeapon.conditionLossPerSecondSpinning`.
    pub condition_loss_spinning: f32,
    /// `SpinUpWeapon.projectileThicknessOverride` (`GetOverrideProjectileThickness`).
    pub projectile_thickness_override: Option<f32>,
    pub bow_string: Option<super::bow_string::BowString>,
}

/// A `Projectile` prefab.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectileDef {
    /// `name` (the prefab's short name, AntiHack's log subject).
    pub name: String,
    pub damage_types: Vec<(usize, f32)>,
    pub damage_distances: (f32, f32),
    pub damage_multipliers: (f32, f32),
    pub drag: f32,
    pub gravity_modifier: f32,
    pub thickness: f32,
    pub initial_distance: f32,
    pub penetration_power: f32,
    pub water_integrity_loss: f32,
    pub remain_in_world: bool,
    pub do_hit_effects: bool,
    pub play_default_hit_effects: bool,
    /// `clientEffectData.UseCustomEffect`.
    pub use_custom_effect: bool,
    pub client_effect_prefab: Option<String>,
    /// `breakProbability`, `conditionLoss`, `stickProbability` (`CreateWorldProjectile`).
    pub break_probability: f32,
    pub condition_loss: f32,
    pub stick_probability: f32,
    /// `damageProperties` asset name (`HitInfo.damageProperties` of its hits).
    pub damage_properties: Option<String>,
}

/// `ItemModProjectile` with its `projectileObject` resolved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AmmoDef {
    pub ammo_type: i32,
    pub num_projectiles: i32,
    pub projectile_spread: f32,
    pub projectile_velocity: f32,
    pub projectile_velocity_spread: f32,
    pub barrel_condition_loss: f32,
    pub category: String,
    /// `projectileObject.resourcePath` (the client-side projectile effect).
    pub projectile_object: String,
    pub attack_effect_override: Option<String>,
    pub projectile: ProjectileDef,
    pub impact_spawn: Option<super::projectile_mods::ImpactSpawn>,
    pub radial: Vec<super::projectile_mods::RadialDamage>,
}

impl AmmoDef {
    /// port: ItemModProjectile.IsAmmo
    #[crate::probe::hit]
    pub fn is_ammo(&self, types: i32) -> bool {
        self.ammo_type & types != 0
    }
}

/// `Rust.AmmoTypes` by name; the dump writes flags as comma-joined names or a number.
pub fn ammo_types(s: &str) -> i32 {
    const NAMES: [&str; 19] = [
        "PISTOL_9MM",
        "RIFLE_556MM",
        "SHOTGUN_12GUAGE",
        "BOW_ARROW",
        "HANDMADE_SHELL",
        "ROCKET",
        "NAILS",
        "AMMO_40MM",
        "SNOWBALL",
        "SPEARGUN_BOLT",
        "TORPEDO",
        "MLRS_ROCKET",
        "MISSILE_SEEKING",
        "CATAPULT_BOULDER",
        "BALLISTA_ARROW",
        "DART",
        "CANNONBALL",
        "PAINTBALL",
        "MORTAR",
    ];
    s.split(',')
        .map(str::trim)
        .map(|n| {
            NAMES
                .iter()
                .position(|x| *x == n)
                .map_or_else(|| n.parse().unwrap_or(0), |i| 1 << i)
        })
        .fold(0, |a, b| a | b)
}

pub(super) fn f(v: &Value, key: &str, default: f32) -> f32 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().map_or(default, |x| x as f32),
        Some(Value::String(s)) => s.parse().unwrap_or(default),
        _ => default,
    }
}

pub(super) fn b(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub(super) fn pair(v: &Value, key: &str, default: (f32, f32)) -> (f32, f32) {
    v.get(key)
        .map_or(default, |p| (f(p, "x", default.0), f(p, "y", default.1)))
}

/// The `BaseProjectile` block of a prefab whose chain has it.
pub fn weapon(v: &Value, chain: &[String]) -> Option<WeaponFields> {
    if !chain.iter().any(|c| c == "BaseProjectile") {
        return None;
    }
    Some(WeaponFields {
        deploy_delay: f(v, "deployDelay", 1.0),
        repeat_delay: f(v, "repeatDelay", 0.5),
        animation_delay: f(v, "animationDelay", 0.0),
        reload_time: f(v, "reloadTime", 1.0),
        fractional_reload: b(v, "fractionalReload", false),
        reload_start_duration: f(v, "reloadStartDuration", 0.0),
        reload_fraction_duration: f(v, "reloadFractionDuration", 0.0),
        reload_end_duration: f(v, "reloadEndDuration", 0.0),
        send_reload_signal_from_server: b(v, "sendReloadSignalFromServer", false),
        can_unload_ammo: b(v, "canUnloadAmmo", true),
        can_change_fire_modes: b(v, "canChangeFireModes", true),
        is_burst_weapon: b(v, "isBurstWeapon", false),
        default_on: b(v, "defaultOn", true),
        max_attack_effect_distance: f(v, "maxAttackEffectDistance", 400.0),
        attack_fx: s(v, "attackFX"),
        damage_scale: f(v, "damageScale", 1.0),
        distance_scale: f(v, "distanceScale", 1.0),
        far_damage_scale: f(v, "farDamageScale", -1.0),
        far_distance_scale: f(v, "farDistanceScale", -1.0),
        projectile_velocity_scale: f(v, "projectileVelocityScale", 1.0),
        override_projectile: s(v, "OverrideProjectile").map(|r| ref_name(&r).to_owned()),
        internal_burst_fire_rate_scale: f(v, "internalBurstFireRateScale", 0.8),
        aim_cone: f(v, "aimCone", 0.0),
        magazine: magazine(v.get("primaryMagazine").unwrap_or(&Value::Null)),
        automatic: b(v, "automatic", false),
        internal_burst_aim_cone_scale: f(v, "internalBurstAimConeScale", 0.8),
        aimcone_curve: super::recoil::aimcone_curve(v),
        usable_by_turret: b(v, "usableByTurret", true),
        turret_damage_scale: f(v, "turretDamageScale", 0.35),
        large_turret_weapon: b(v, "largeTurretWeapon", false),
        turret_reload_duration_override: f(v, "turretReloadDurationOverride", -1.0),
        spin_up_time: chain.iter().any(|c| c == "SpinUpWeapon").then(|| f(v, "spinUpTime", 1.0)),
        condition_loss_spinning: f(v, "conditionLossPerSecondSpinning", 1.0),
        projectile_thickness_override: chain.iter().any(|c| c == "SpinUpWeapon").then(|| f(v, "projectileThicknessOverride", 0.5)),
        bow_string: super::bow_string::bow_string(v, chain),
    })
}

/// A serialized `BaseProjectile.Magazine`.
pub fn magazine(m: &Value) -> MagazineDef {
    let def = m.get("definition").unwrap_or(&Value::Null);
    MagazineDef {
        built_in_size: f(def, "builtInSize", 0.0) as i32,
        ammo_types: def.get("ammoTypes").and_then(Value::as_str).map_or(0, ammo_types),
        capacity: f(m, "capacity", 0.0) as i32,
        contents: f(m, "contents", 0.0) as i32,
        ammo_type: s(m, "ammoType").map(|r| ref_name(&r).to_owned()),
        allow_ammo_switching: b(m, "allowAmmoSwitching", true),
        allow_player_reloading: b(m, "allowPlayerReloading", true),
    }
}

fn projectile(p: &Value) -> ProjectileDef {
    ProjectileDef {
        name: s(p, "$name").unwrap_or_default(),
        damage_types: p
            .get("damageTypes")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|d| {
                        Some((damage_type(d.get("type")?.as_str()?)?, f(d, "amount", 0.0)))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        damage_distances: pair(p, "damageDistances", (10.0, 100.0)),
        damage_multipliers: pair(p, "damageMultipliers", (1.0, 0.8)),
        drag: f(p, "drag", 0.0),
        gravity_modifier: f(p, "gravityModifier", 1.0),
        thickness: f(p, "thickness", 0.0),
        initial_distance: f(p, "initialDistance", 0.0),
        penetration_power: f(p, "penetrationPower", 1.0),
        water_integrity_loss: f(p, "waterIntegrityLoss", 0.1),
        remain_in_world: b(p, "remainInWorld", false),
        do_hit_effects: b(p, "doHitEffects", true),
        play_default_hit_effects: b(p, "playDefaultHitEffects", true),
        use_custom_effect: p
            .get("clientEffectData")
            .is_some_and(|c| b(c, "UseCustomEffect", false)),
        client_effect_prefab: s(p, "clientEffectPrefab"),
        break_probability: f(p, "breakProbability", 0.0),
        condition_loss: f(p, "conditionLoss", 0.0),
        stick_probability: f(p, "stickProbability", 1.0),
        damage_properties: s(p, "damageProperties").map(|r| ref_name(&r).to_owned()),
    }
}

/// An item's `ItemModProjectile` and the `projectile` the dump resolved for it.
pub fn ammo(components: &[Map<String, Value>], projectile_json: &Value) -> Option<AmmoDef> {
    let m = super::projectile_mods::projectile_component(components)?;
    let (impact_spawn, radial) = (
        super::projectile_mods::impact_spawn(m),
        super::projectile_mods::radial(components, m),
    );
    let c = Value::Object(m.clone());
    Some(AmmoDef {
        ammo_type: c
            .get("ammoType")
            .and_then(Value::as_str)
            .map_or(0, ammo_types),
        num_projectiles: f(&c, "numProjectiles", 1.0) as i32,
        projectile_spread: f(&c, "projectileSpread", 0.0),
        projectile_velocity: f(&c, "projectileVelocity", 100.0),
        projectile_velocity_spread: f(&c, "projectileVelocitySpread", 0.0),
        barrel_condition_loss: f(&c, "barrelConditionLoss", 0.0),
        category: s(&c, "category").unwrap_or_else(|| "bullet".into()),
        projectile_object: s(&c, "projectileObject").unwrap_or_default(),
        attack_effect_override: s(&c, "attackEffectOverride"),
        projectile: projectile(projectile_json),
        impact_spawn,
        radial,
    })
}

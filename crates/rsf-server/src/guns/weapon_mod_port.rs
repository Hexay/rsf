//! `ProjectileWeaponMod` statics and lifecycle over plain mod state (ProjectileWeaponMod.cs:20-30,
//! 108-126, 172-208, 318-358, 404-415). Breadth pass: unwired; `guns::attachments` holds the
//! live multiplier.

/// `ProjectileWeaponMod.Modifier`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Modifier {
    pub enabled: bool,
    pub scalar: f32,
    pub offset: f32,
}

/// The mod fields the statics read.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WeaponModState {
    pub needs_on_for_effects: bool,
    /// `HasFlag(Flags.On)`.
    pub on: bool,
    pub server_zoom_level: i32,
    pub projectile_damage: Modifier,
    pub projectile_distance: Modifier,
    pub projectile_velocity: Modifier,
    pub magazine_capacity: Modifier,
    pub sight_aim_cone: Modifier,
    pub hip_aim_cone: Modifier,
    pub repeat_delay: Modifier,
    pub recoil: Modifier,
    pub aimsway: Modifier,
    pub aimsway_speed: Modifier,
}

/// One of the static `Select*` selectors (`ProjectileWeaponMod..cctor`).
pub type Selector = fn(&WeaponModState) -> Modifier;

/// port: ProjectileWeaponMod..cctor — the `Select*` modifier selectors, in declaration order:
/// damage, distance, velocity, mag cap, sight cone, hip cone, repeat delay, recoil, sway, sway speed.
#[crate::probe::hit]
pub fn selectors() -> [Selector; 10] {
    [
        |m| m.projectile_damage,
        |m| m.projectile_distance,
        |m| m.projectile_velocity,
        |m| m.magazine_capacity,
        |m| m.sight_aim_cone,
        |m| m.hip_aim_cone,
        |m| m.repeat_delay,
        |m| m.recoil,
        |m| m.aimsway,
        |m| m.aimsway_speed,
    ]
}

/// port: ProjectileWeaponMod.IsValid — a mod that needs `On` counts only when on (unless bypassed).
#[crate::probe::hit]
pub fn is_valid(m: Option<&WeaponModState>, bypass_mod_toggles: bool) -> bool {
    match m {
        Some(m) if m.needs_on_for_effects && !bypass_mod_toggles => m.on,
        Some(_) => true,
        None => false,
    }
}

/// port: ProjectileWeaponMod.SumModValues — the enabled values of valid mods (`None` = a child
/// that is not a weapon mod).
#[crate::probe::hit]
pub fn sum_mod_values(mods: &[Option<WeaponModState>], select: Selector, value: impl Fn(Modifier) -> f32, bypass: bool) -> f32 {
    let mut num = 0.0f32;
    for m in mods {
        if is_valid(m.as_ref(), bypass)
            && let Some(m) = m
        {
            let arg = select(m);
            if arg.enabled {
                num += value(arg);
            }
        }
    }
    num
}

/// port: ProjectileWeaponMod.AvgModValues — `def` when no mod counts.
#[crate::probe::hit]
pub fn avg_mod_values(mods: &[Option<WeaponModState>], select: Selector, value: impl Fn(Modifier) -> f32, def: f32, bypass: bool) -> f32 {
    let mut num = 0.0f32;
    let mut num2 = 0i32;
    for m in mods {
        if is_valid(m.as_ref(), bypass)
            && let Some(m) = m
        {
            let arg = select(m);
            if arg.enabled {
                num += value(arg);
                num2 += 1;
            }
        }
    }
    if num2 <= 0 {
        return def;
    }
    (f64::from(num) / f64::from(num2 as f32)) as f32
}

/// port: ProjectileWeaponMod.ServerInit — `Disabled` set (network update) before the base init;
/// returns the flag to set.
#[crate::probe::hit]
pub fn server_init_disabled() -> bool {
    true
}

/// port: ProjectileWeaponMod.PostServerLoad — `limitNetworking` = `HasFlag(Disabled)`.
#[crate::probe::hit]
pub fn post_server_load_limit_networking(disabled: bool) -> bool {
    disabled
}

/// port: ProjectileWeaponMod.Load — `serverZoomLevel` from `msg.projectileWeaponMod`.
#[crate::probe::hit]
pub fn load(m: &mut WeaponModState, saved_zoom_level: Option<i32>) {
    if let Some(z) = saved_zoom_level {
        m.server_zoom_level = z;
    }
}

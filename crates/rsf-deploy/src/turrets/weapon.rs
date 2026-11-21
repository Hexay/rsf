//! Projectile helpers a turret's gun reads: the skin's override projectile, the weapon mods'
//! scalar products and offset sums, and the internal burst mode.

/// `ItemModProjectile.SkinOverride`: (`SkinnedWeapon.resourceID`, `OverrideProjectile` path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinOverride {
    pub weapon_prefab: u32,
    pub projectile: String,
}

/// port: ItemModProjectile.GetOverrideProjectile — the first override for the firing prefab,
/// else `projectileObject`.
pub fn get_override_projectile<'a>(overrides: &'a [SkinOverride], projectile: &'a str, firing_prefab: u32) -> &'a str {
    overrides.iter().find(|o| o.weapon_prefab == firing_prefab).map_or(projectile, |o| o.projectile.as_str())
}

/// port: ProjectileWeaponMod.Mult(BaseEntity,Func,Func,Boolean) — `children` none: 1;
/// `mul_mod_values` = `MulModValues` over them.
pub fn mult<C>(children: Option<&C>, mul_mod_values: impl FnOnce(&C) -> f32) -> f32 {
    children.map_or(1.0, mul_mod_values)
}

/// port: ProjectileWeaponMod.Sum(BaseEntity,Func,Func,Boolean) — `children` none: 0;
/// `sum_mod_values` = `SumModValues` over them.
pub fn sum<C>(children: Option<&C>, sum_mod_values: impl FnOnce(&C) -> f32) -> f32 {
    children.map_or(0.0, sum_mod_values)
}

/// port: BaseProjectile.UsingInternalBurstMode — `burst_disabled` = `IsBurstDisabled()`.
pub fn using_internal_burst_mode(burst_disabled: bool, is_burst_weapon: bool) -> bool {
    !burst_disabled && is_burst_weapon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_by_prefab() {
        let o = [SkinOverride { weapon_prefab: 7, projectile: "skin.prefab".into() }];
        assert_eq!(get_override_projectile(&o, "base.prefab", 7), "skin.prefab");
        assert_eq!(get_override_projectile(&o, "base.prefab", 8), "base.prefab");
    }

    #[test]
    fn mods_defaults_without_children() {
        let kids = vec![2.0f32, 3.0];
        assert_eq!(mult(None::<&Vec<f32>>, |c| c.iter().product()), 1.0);
        assert_eq!(mult(Some(&kids), |c| c.iter().product()), 6.0);
        assert_eq!(sum(None::<&Vec<f32>>, |c| c.iter().sum()), 0.0);
        assert!(!using_internal_burst_mode(true, true) && using_internal_burst_mode(false, true));
    }
}

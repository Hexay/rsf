//! AttackEntity / BaseProjectile fields by vanilla name (crate::vector): the prefab constants ours
//! reads (read-only). `nextAttackTime` has no reader: the probe records it null on these nodes.

use bevy_ecs::prelude::{Entity, World};

use crate::probe::{V, inventory};
use crate::truth::fields::Fields;
use crate::truth::projectile::WeaponFields;

fn fields(w: &World, e: Entity) -> Option<&Fields> {
    crate::deployable::ctx::prefab(w, e).map(|p| &p.fields)
}

fn projectile(w: &World, e: Entity) -> Option<&WeaponFields> {
    fields(w, e)?.projectile.as_ref()
}

/// `AttackEntity.repeatDelay`: a gun's, a melee weapon's or a thrown weapon's.
fn repeat_delay(w: &World, e: Entity) -> Option<f32> {
    let f = fields(w, e)?;
    f.projectile.as_ref().map(|p| p.repeat_delay).or(f.melee.as_ref().map(|m| m.repeat_delay)).or(f.weapon.thrown.as_ref().map(|t| t.repeat_delay))
}

inventory::submit! {
    super::Field { path: "repeatDelay", read: |w, e| repeat_delay(w, e).map(V::F32), set: None }
}

inventory::submit! {
    super::Field { path: "canBeUsedWithShield", read: |w, e| fields(w, e)?.base.held_shield.map(V::Bool), set: None }
}

macro_rules! projectile_consts {
    ($($path:literal => |$f:ident| $val:expr;)*) => {$(
        inventory::submit! {
            super::Field { path: $path, read: |w, e| projectile(w, e).map(|$f| V::from($val)), set: None }
        }
    )*};
}

projectile_consts! {
    "aimCone" => |f| f.aim_cone;
    "automatic" => |f| f.automatic;
    "isBurstWeapon" => |f| f.is_burst_weapon;
    "canChangeFireModes" => |f| f.can_change_fire_modes;
    "internalBurstFireRateScale" => |f| f.internal_burst_fire_rate_scale;
    "reloadTime" => |f| f.reload_time;
    "fractionalReload" => |f| f.fractional_reload;
    "turretReloadDurationOverride" => |f| f.turret_reload_duration_override;
}

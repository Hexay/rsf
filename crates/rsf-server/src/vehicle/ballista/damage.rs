//! A gun's damage overrides: a hit on a gun on its Ballista lands on the Ballista, a Cannon's
//! (and Mortar's) rider takes less. `BallistaGun.OnDied`'s owner `Die()` is not ported: its
//! `Kill(Gib)` unparents the gun first (`BaseEntity.DoServerDestroy`), so vanilla never gets there.

use bevy_ecs::prelude::*;

use crate::combat::hit::HitInfo;
use crate::truth::Protections;
use crate::vehicle::prefab;

/// port: BallistaGun.Hurt — `HasParent() && HasOwner()`: the Ballista takes the hit
/// (`BaseVehicle.Hurt`; its `DoExplosionForce` pushes the rigidbody, not run here).
#[crate::probe::hit]
pub fn hurt_owner(world: &World, e: Entity) -> Option<Entity> {
    prefab(world, e).filter(|i| i.is("BallistaGun"))?;
    super::owner::owner(world, e)
}

/// port: Cannon.ScaleDamageForPlayer (Mortar inherits it) — the base's first (BaseVehicleSeat →
/// its vehicle's: none on an unparented gun, safe zones unported), then `mountedProtection`,
/// whatever `UseProtection` says.
#[crate::probe::hit]
pub fn scale_damage_for_player(world: &World, seat: Entity, info: &mut HitInfo) {
    let gun = prefab(world, seat).filter(|i| i.is("Cannon")).and_then(|i| i.fields.vehicle.as_ref()?.gun.as_ref());
    let Some(name) = gun.and_then(|g| g.mounted_protection.as_deref()) else { return };
    if let Some(p) = world.resource::<Protections>().get(name) {
        crate::combat::protection::scale(&p.0, info);
    }
}

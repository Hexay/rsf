//! What a horse's armour and a vehicle's `riderProtection` take off a hit.

use bevy_ecs::prelude::*;

use super::horse_inventory::gear;
use crate::combat::hit::HitInfo;
use crate::combat::protection::{Amounts, scale};
use crate::deployable::ctx::is;
use crate::truth::horse::AnimalEquipment;
use crate::truth::protection::Protections;

/// ProtectionProperties.Add over the horse's equipment, as EquipmentUpdate fills a cleared one.
fn worn(world: &World, horse: Entity, of: impl Fn(&AnimalEquipment) -> Option<&str>) -> Amounts {
    let mut sum = Amounts::default();
    for g in gear(world, horse) {
        if let Some(p) = of(&g).and_then(|name| world.resource::<Protections>().get(name)) {
            for (s, a) in sum.iter_mut().zip(p.0) {
                *s += a;
            }
        }
    }
    sum
}

/// A horse's `baseProtection`; `None` for anything else.
/// Gotcha: ServerInit's EquipmentUpdate clears the prefab's own amounts, so a bare horse has none.
pub fn animal(world: &World, e: Entity) -> Option<Amounts> {
    is(world, e, "RidableHorse").then(|| worn(world, e, |g| g.animal_protection.as_deref()))
}

/// port: RidableHorse.ScaleDamageForPlayer
/// port: Bike.ScaleDamageForPlayer — only with `UseProtection`.
/// port: Snowmobile.ScaleDamageForPlayer
/// port: TrainEngine.ScaleDamageForPlayer
/// port: ModularCar.ScaleDamageForPlayer
/// port: VehicleModuleSeating.ScaleDamageForPlayer — of the module the seat belongs to (`IsOnThisModule`).
/// `seat` is the mountable (BaseVehicleSeat passes it to its vehicle).
#[crate::probe::hit]
pub fn scale_rider_damage(world: &World, seat: Entity, info: &mut HitInfo) {
    let Some(v) = super::vehicle_of(world, seat) else { return };
    if is(world, v, "RidableHorse") {
        return scale(&worn(world, v, |g| g.rider_protection.as_deref()), info);
    }
    if is(world, v, "Bike") && !info.use_protection {
        return;
    }
    let name = super::prefab(world, v).and_then(|p| p.fields.vehicle.as_ref()?.rider_protection.as_deref());
    if let Some(p) = name.and_then(|n| world.resource::<Protections>().get(n)) {
        scale(&p.0, info);
    }
}

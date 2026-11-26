//! Modular-car damage calls that take a held [`H::Hit`]: the hand ports, with the hit borrowed
//! from the cx beside the world.

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::vehicle::car_damage;

impl EcsCx<'_> {
    /// The world and the held hit `h`, borrowed together.
    fn with_hit<R>(&mut self, h: H, f: impl FnOnce(&mut bevy_ecs::prelude::World, &mut crate::combat::hit::HitInfo) -> R) -> R {
        let H::Hit(i) = h else { unbound(&format!("hit handle {h:?}")) };
        let Self { world, hits, .. } = self;
        let hit = hits.get_mut(i as usize).unwrap_or_else(|| unbound("hit handle"));
        f(&mut **world, hit)
    }
}

impl T_BaseModularVehicle for EcsCx<'_> {
    /// Virtual: ModularCar's override (BaseModularVehicle's own is not ported).
    fn BaseModularVehicle__ModuleHurt(&mut self, this: H, hurt_module: H, info: H) {
        let (car, module) = (self.e(this), self.e(hurt_module));
        if !crate::deployable::ctx::is(self.world, car, "ModularCar") {
            unbound("BaseModularVehicle.ModuleHurt off a ModularCar");
        }
        self.with_hit(info, |w, h| car_damage::car_module_hurt(w, car, module, h));
    }
}

impl T_BaseVehicle for EcsCx<'_> {
    /// The port's `Health() <= 0` is for its own callers' `Die`; vanilla's `Hurt` returns nothing.
    fn BaseVehicle__Hurt__nv(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| {
            car_damage::base_vehicle_hurt(w, e, h);
        });
    }
}

impl T_BaseVehicleModule for EcsCx<'_> {
    fn BaseVehicleModule__Hurt__nv(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| car_damage::vehicle_module_hurt(w, e, h));
    }

    fn BaseVehicleModule__get_Vehicle(&mut self, this: H) -> H {
        H::of(crate::vehicle::base_vehicle::module_vehicle(self.world, self.e(this)))
    }

    fn BaseVehicleModule__get_IsOnAVehicle(&mut self, this: H) -> bool {
        crate::vehicle::base_vehicle::is_on_a_vehicle(self.world, self.e(this))
    }
}

impl T_VehicleModuleStorage for EcsCx<'_> {
    fn VehicleModuleStorage__Hurt__nv(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| car_damage::storage_module_hurt(w, e, h));
    }

    fn VehicleModuleStorage__TrySpawnExplosion(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| crate::vehicle::crude_explosion::try_spawn_explosion(w, e, h));
    }
}

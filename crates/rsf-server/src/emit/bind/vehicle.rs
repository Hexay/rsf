//! Modular-car damage calls that take a held [`H::Hit`]: the hand ports, with the hit borrowed
//! from the cx beside the world.

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::vehicle::base_vehicle::owner::OwnerEntry;
use crate::vehicle::car_damage;
use rsf_physics::Vec3;

impl EcsCx<'_> {
    /// The world and the held hit `h`, borrowed together.
    fn with_hit<R>(&mut self, h: H, f: impl FnOnce(&mut bevy_ecs::prelude::World, &mut crate::combat::hit::HitInfo) -> R) -> R {
        let H::Hit(i) = h else { unbound(&format!("hit handle {h:?}")) };
        let Self { world, hits, .. } = self;
        let hit = hits.get_mut(i as usize).unwrap_or_else(|| unbound("hit handle"));
        f(world, hit)
    }

    /// A BaseVehicle's `OwnerEntry` (the field defaults without one), else `None`.
    pub(super) fn owner_entry(&self, this: H) -> Option<OwnerEntry> {
        let e = self.e(this);
        crate::deployable::ctx::is(&self.world, e, "BaseVehicle").then(|| self.world.get::<OwnerEntry>(e).copied().unwrap_or_default())
    }

    /// `f` on a BaseVehicle's `OwnerEntry`, inserted if it had none.
    pub(super) fn update_owner_entry(&mut self, this: H, f: impl FnOnce(&mut OwnerEntry)) {
        let mut o = self.owner_entry(this).unwrap_or_else(|| unbound(&format!("owner entry of {this:?}")));
        f(&mut o);
        let e = self.e(this);
        self.world.entity_mut(e).insert(o);
    }

    fn owner_field<T>(&self, this: H, f: impl FnOnce(OwnerEntry) -> T) -> T {
        f(self.owner_entry(this).unwrap_or_else(|| unbound(&format!("owner entry of {this:?}"))))
    }
}

impl T_BaseModularVehicle for EcsCx<'_> {
    T_BaseModularVehicle_generated!();
    /// Virtual: ModularCar's override (BaseModularVehicle's own is not ported).
    fn BaseModularVehicle__ModuleHurt(&mut self, this: H, hurt_module: H, info: H) {
        let (car, module) = (self.e(this), self.e(hurt_module));
        if !crate::deployable::ctx::is(&self.world, car, "ModularCar") {
            unbound("BaseModularVehicle.ModuleHurt off a ModularCar");
        }
        self.with_hit(info, |w, h| car_damage::car_module_hurt(w, car, module, h));
    }
}

impl T_BaseVehicle for EcsCx<'_> {
    T_BaseVehicle_generated!();
    /// The port's `Health() <= 0` is for its own callers' `Die`; vanilla's `Hurt` returns nothing.
    fn BaseVehicle__Hurt__nv(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| {
            car_damage::base_vehicle_hurt(w, e, h);
        });
    }

    fn BaseVehicle__safeAreaOrigin(&mut self, this: H) -> Vec3 {
        self.owner_field(this, |o| o.safe_origin)
    }

    fn set_BaseVehicle__safeAreaOrigin(&mut self, this: H, v: Vec3) {
        self.update_owner_entry(this, |o| o.safe_origin = v);
    }

    fn BaseVehicle__safeAreaRadius(&mut self, this: H) -> f32 {
        self.owner_field(this, |o| o.safe_radius)
    }

    fn set_BaseVehicle__safeAreaRadius(&mut self, this: H, v: f32) {
        self.update_owner_entry(this, |o| o.safe_radius = v);
    }

    fn BaseVehicle__spawnTime(&mut self, this: H) -> f32 {
        self.owner_field(this, |o| o.spawn_time)
    }

    fn set_BaseVehicle__spawnTime(&mut self, this: H, v: f32) {
        self.update_owner_entry(this, |o| o.spawn_time = v);
    }
}

impl T_BaseVehicleModule for EcsCx<'_> {
    T_BaseVehicleModule_generated!();
    fn BaseVehicleModule__Hurt__nv(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| car_damage::vehicle_module_hurt(w, e, h));
    }

    fn BaseVehicleModule__get_Vehicle(&mut self, this: H) -> H {
        H::of(crate::vehicle::base_vehicle::module_vehicle(&self.world, self.e(this)))
    }

    fn BaseVehicleModule__get_IsOnAVehicle(&mut self, this: H) -> bool {
        crate::vehicle::base_vehicle::is_on_a_vehicle(&self.world, self.e(this))
    }
}

impl T_VehicleModuleStorage for EcsCx<'_> {
    T_VehicleModuleStorage_generated!();
    fn VehicleModuleStorage__Hurt__nv(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| car_damage::storage_module_hurt(w, e, h));
    }

    fn VehicleModuleStorage__TrySpawnExplosion(&mut self, this: H, info: H) {
        let e = self.e(this);
        self.with_hit(info, |w, h| crate::vehicle::crude_explosion::try_spawn_explosion(w, e, h));
    }
}

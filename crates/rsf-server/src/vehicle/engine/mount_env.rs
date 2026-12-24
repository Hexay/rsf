//! The server side of `rsf_vehicle::mountable::MountEnv`: the rigid-body leaves
//! `BaseVehicle.DoExplosionForce` reads on a modular car; the rest are still the server's inline
//! code, so those leaves panic with the vanilla member (see entity_env.rs).

use rsf_vehicle::math::V3;
use rsf_vehicle::mountable::{MountEnv, MountPoint};

use super::env::WorldEnv;

impl MountEnv for WorldEnv<'_> {
    fn mounted_valid(&mut self, _ent: u64) -> Option<u64> {
        unimplemented!("BaseMountable._mounted.IsValid")
    }

    fn base_do_server_destroy(&mut self, _ent: u64) {
        unimplemented!("BaseEntity.DoServerDestroy")
    }

    fn base_spawn(&mut self, _ent: u64) {
        unimplemented!("BaseNetworkable.Spawn")
    }

    fn spawn_sub_entities(&mut self, _ent: u64) {
        unimplemented!("BaseVehicle.SpawnSubEntities")
    }

    fn is_moving(&mut self, _ent: u64) -> bool {
        unimplemented!("BaseVehicle.IsMoving")
    }

    fn has_ai_input(&mut self, _ent: u64) -> bool {
        unimplemented!("BaseVehicle.aiInputProvider")
    }

    fn has_mount_points(&mut self, _ent: u64) -> bool {
        unimplemented!("BaseVehicle.HasMountPoints")
    }

    fn mount_points(&mut self, _ent: u64) -> Vec<MountPoint> {
        unimplemented!("BaseVehicle.allMountPoints")
    }

    fn mountable_any_mounted(&mut self, _ent: u64) -> bool {
        unimplemented!("BaseMountable.AnyMounted")
    }

    /// A modular car's `rigidBody.isKinematic`: `BaseModularVehicle.ServerInit` clears it, and only
    /// `DisablePhysics` (ModularCarGarage's hold on it) sets it: CarPhysics'
    /// `kinematicWhileAsleep` is false on every car prefab (truth entities.json). `None`: no `rigidBody` (a module's), or one off a car.
    fn body_kinematic(&mut self, ent: u64) -> Option<bool> {
        let e = self.ent(ent)?;
        let info = crate::vehicle::prefab(self.world, e).filter(|i| i.fields.vehicle.as_ref().is_some_and(|v| v.has_rigid_body))?;
        // TODO(exact): no Rigidbody off modular cars (boats, helis, trains…), so DoExplosionForce's push is dropped there
        info.is("ModularCar").then(|| crate::vehicle::modular_car::lift_hold::is_kinematic(self.world, e))
    }

    /// The push lands in the car body's PhysX accumulators (`Car::body`) after the call's transform sync
    /// (`vehicle::car_sync`: a refresh's moved colliders re-placed, the automatic inertia re-derived); a replay's pose
    /// still moves by vanilla's pinned track (`vehicle::track`, pin `vehicle_tracks`), which carries this push as it
    /// carries `DoPushAction`'s.
    fn add_explosion_force(&mut self, ent: u64, force: f32, pos: V3, radius: f32, upwards: f32) {
        let Some(e) = self.ent(ent) else { return };
        if self.world.get::<super::Engine>(e).is_none_or(|en| en.0.kind != rsf_vehicle::Kind::ModularCar) {
            unimplemented!("Rigidbody.AddExplosionForce off a modular car")
        }
        if let Err(why) = crate::vehicle::car_sync::sync(self.world, e) {
            return crate::vehicle::car_sync::failed(self.world, e, &why);
        }
        let Some(mut en) = self.world.get_mut::<super::Engine>(e) else { return };
        let at = rsf_physics::v3(pos[0], pos[1], pos[2]);
        let pushed = en.0.car.body.add_explosion_force(force, at, radius, upwards);
        if let Err(why) = pushed {
            crate::vehicle::car_sync::failed(self.world, e, &why);
        }
    }

    fn up(&mut self, _ent: u64) -> V3 {
        unimplemented!("Transform.up")
    }

    fn run_effect(&mut self, _path: &str, _pos: V3, _normal: V3) {
        unimplemented!("Effect.server.Run")
    }

    fn process_collision(&mut self, _ent: u64, _collision: u64) {
        unimplemented!("GroundVehicle.ProcessCollision")
    }
}

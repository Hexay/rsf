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
    /// `DisablePhysics` (ModularCarGarage's lift lock, not ported) sets it: CarPhysics'
    /// `kinematicWhileAsleep` is false on every car prefab (truth entities.json).
    fn body_kinematic(&mut self, ent: u64) -> Option<bool> {
        let e = self.ent(ent)?;
        let info = crate::vehicle::prefab(self.world, e).filter(|i| i.is("ModularCar")).unwrap_or_else(|| unimplemented!("rigidBody.isKinematic off a modular car"));
        info.fields.vehicle.as_ref().is_some_and(|v| v.has_rigid_body).then_some(false)
    }

    /// A replay's body moves by vanilla's pinned track (`vehicle::track`, pin `vehicle_tracks`),
    /// which carries this push as it carries `DoPushAction`'s. TODO(exact): live, ours has no car
    /// rigidbody simulation to push.
    fn add_explosion_force(&mut self, _ent: u64, _force: f32, _pos: V3, _radius: f32, _upwards: f32) {}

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

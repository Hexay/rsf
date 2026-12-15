//! The server side of `rsf_vehicle::ground::GroundEnv`. Wired: `Bike.GetFuelFraction`
//! (`inputs::bike_fuel_fraction`) and `ModularCar.DoDecayDamage` (`car::do_decay_damage`), which
//! reach only the supertraits' leaves; the rest panic with their vanilla member (see entity_env.rs).

use rsf_vehicle::ground::GroundEnv;
use rsf_vehicle::math::V3;

use super::env::WorldEnv;

impl GroundEnv for WorldEnv<'_> {
    fn steer_angle(&mut self, _ent: u64) -> f32 {
        unimplemented!("CarPhysics.SteerAngle")
    }

    fn drive_wheel_velocity(&mut self, _ent: u64) -> f32 {
        unimplemented!("CarPhysics.DriveWheelVelocity")
    }

    fn sidecar_hinge_z(&mut self, _ent: u64) -> f32 {
        unimplemented!("Bike.sidecarPhysicsHinge")
    }

    fn associated_item_condition_max(&mut self, _ent: u64) -> f32 {
        unimplemented!("ModularCar.AssociatedItemDef.condition.max")
    }

    // TODO(exact): the ServerInit leaves; start_list's lockstep TABLE owns these invokes and their draws.
    fn base_server_init(&mut self, _ent: u64) {
        unimplemented!("BaseVehicle.ServerInit")
    }

    fn create_car_physics(&mut self, _ent: u64) {
        unimplemented!("ModularCar.carPhysics")
    }

    fn spawn_preassigned_modules(&mut self, _ent: u64) {
        unimplemented!("ModularCar.SpawnPreassignedModules")
    }

    fn realtime(&self) -> f32 {
        unimplemented!("Time.realtimeSinceStartup")
    }

    fn all_cars_add(&mut self, _ent: u64) {
        unimplemented!("ModularCar.allCarsList")
    }

    fn main_chassis_collider(&mut self, _ent: u64) -> (V3, V3) {
        unimplemented!("ModularCar.mainChassisCollider")
    }

    fn invoke_randomized(&mut self, _ent: u64, _method: &'static str, _delay: f32, _repeat: f32, _random: f32) {
        unimplemented!("MonoBehaviour.InvokeRandomized")
    }

    fn init_body(&mut self, _ent: u64, _car_physics: bool, _ray_length: Option<f32>) {
        unimplemented!("GroundVehicle.ServerInit body setup")
    }

    fn fuel_instance_id(&mut self, _ent: u64) -> u64 {
        unimplemented!("EntityFuelSystem.GetInstanceID")
    }

    fn set_fuel_instance_id(&mut self, _ent: u64, _id: u64) {
        unimplemented!("EntityFuelSystem.SetInstanceID")
    }

    fn network_time_cached(&mut self, _ent: u64) -> f32 {
        unimplemented!("BaseVehicle.GetNetworkTime")
    }
}

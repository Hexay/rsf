//! A delivery drone's state: vanilla's unsaved fields and its errand's steps, set at spawn, load and launch.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::DeliveryDrone;

use super::drone_motors::Input;
use super::{Timer, timer};
use crate::deployable::ctx;
use crate::entity::saved::Restored;
use crate::vehicle::parachute_body::FreeBody;

/// `Think`'s `InvokeRandomized`: repeat and random.
pub const THINK: (f32, f32) = (0.5, 0.25);

/// `DeliveryDrone.State`
pub mod state {
    pub const TAKEOFF: i32 = 1;
    pub const FLY_TO_VENDING_MACHINE: i32 = 2;
    pub const DESCEND_TO_VENDING_MACHINE: i32 = 3;
    pub const PICK_UP_ITEMS: i32 = 4;
    pub const ASCEND_BEFORE_RETURN: i32 = 5;
    pub const RETURN_TO_TERMINAL: i32 = 6;
    pub const LANDING: i32 = 7;
}

/// Vanilla's unsaved fields of a [`super::marketplace::DRONE`], its Drone's included.
#[derive(Component, Debug, Clone)]
pub struct DeliveryFlight {
    /// `_sinceLastStateChange`'s real time. Gotcha: 0 until the first change after a load, as vanilla's default RealTimeSince.
    pub state_change: f32,
    pub state_goal: Option<Vec3>,
    pub go_to_y: Option<f32>,
    /// `_sinceLastObstacleBlock`'s time
    pub obstacle_block: f32,
    pub minimum_y_lock: Option<f32>,
    pub pick_up_ticks: i32,
    pub target: Option<Vec3>,
    pub input: Input,
    pub last_input: f32,
    pub avg_terrain_height: f32,
    pub grounded: bool,
    /// The Rigidbody without a PhysX scene.
    pub body: Option<Box<FreeBody>>,
}

impl Default for DeliveryFlight {
    fn default() -> Self {
        Self {
            state_change: 0.0,
            state_goal: None,
            last_input: 0.0,
            go_to_y: None,
            obstacle_block: 0.0,
            minimum_y_lock: None,
            pick_up_ticks: 0,
            target: None,
            input: Input::default(),
            avg_terrain_height: 0.0,
            grounded: true,
            body: None,
        }
    }
}

impl DeliveryFlight {
    /// `SetGoalPosition`
    pub fn set_target(&mut self, p: Vec3) {
        self.go_to_y = None;
        self.state_goal = Some(p);
        self.target = Some(p);
    }

    pub fn set_go_to_y(&mut self, at: Vec3, y: f32) {
        self.go_to_y = Some(y);
        self.target = Some(with_y(at, y));
    }
}

pub fn with_y(v: Vec3, y: f32) -> Vec3 {
    Vec3 { y, ..v }
}

/// port: DeliveryDrone.ServerInit — the map marker is the prefab's child (children.json).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(DeliveryFlight::default());
    ctx::invoke_randomized(world, e, timer(Timer::Think), 0.0, THINK.0, THINK.1);
}

/// port: DeliveryDrone.Setup
#[crate::probe::hit]
pub fn setup(world: &mut World, e: Entity, errand: DeliveryDrone) {
    let now = crate::sim::realtime(world);
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.delivery_drone = Some(Box::new(DeliveryDrone { state: state::TAKEOFF, ..errand }));
    }
    if let Some(mut f) = world.get_mut::<DeliveryFlight>(e) {
        (f.state_change, f.pick_up_ticks) = (now, 0);
    }
}

pub fn errand(world: &World, e: Entity) -> DeliveryDrone {
    world.get::<Restored>(e).and_then(|r| r.0.delivery_drone.as_deref().cloned()).unwrap_or_default()
}

/// `EntityRef<T>.TryGet`
pub fn referred(world: &World, id: u64, class: &str) -> Option<Entity> {
    crate::building::vis::entity_of(world, id).filter(|&e| ctx::is(world, e, class))
}

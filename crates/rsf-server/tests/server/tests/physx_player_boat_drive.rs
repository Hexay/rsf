//! What drives a finished player boat on the real map: sail, engine, rudder.

use bevy_ecs::prelude::Entity;

use super::physx_player_boat::Built;
use crate::base::flags::{ON, RESERVED3};
use crate::conn::convars::ConsoleVars;
use crate::deployable::ctx;
use crate::item_physics::physx::Scene;
use crate::loot::LootInventory;
use crate::math::Vec3;

pub(super) const ENGINE: u32 = 89_844_878;
pub(super) const ANCHOR: u32 = 2_197_720_167;
const LOW_GRADE: i32 = -946_369_541;

/// A boat of `hulls` that keeps its power without players.
pub(super) fn built(hulls: usize) -> Built {
    let mut b = Built::new(hulls);
    b.sim.world_mut().resource_mut::<ConsoleVars>().set("playerboat.powerdownonnoplayers", "false");
    b
}

impl Built {
    /// Along z, the boat's first heading.
    pub(super) fn speed(&self) -> f32 {
        self.sim.world().non_send::<Scene>().world.state(self.body()).v[2]
    }

    /// `steering` for 5 s: the spin about y after it, and the steering then.
    fn steered(&mut self, steering: f32) -> (f32, f32) {
        self.sim.world_mut().get_mut::<crate::vehicle::Vehicle>(self.boat).unwrap().boat_steering = steering;
        self.run(80);
        let w = self.sim.world();
        (w.non_send::<Scene>().world.state(self.body()).w[1], crate::vehicle::player_boat_steering::of(w, self.boat))
    }

    /// An engine amidships that runs, with `amount` fuel in its tank: both.
    pub(super) fn with_engine(&mut self, amount: i32) -> (Entity, Entity) {
        let at = self.position(self.boat);
        let w = self.sim.world_mut();
        let engine = crate::entity::spawn::create_entity(w, ENGINE, Vec3::new(at.x, at.y + 0.6, at.z), Vec3::ZERO).unwrap();
        crate::children::parenting::set_parent(w, engine, Some(self.boat), 0, true, false);
        let tank = crate::vehicle::loot::fuel_storage(w, engine).expect("its tank");
        let fuel = crate::gather::give::create(w, LOW_GRADE, amount).unwrap();
        w.get_mut::<LootInventory>(tank).unwrap().0.insert(fuel).unwrap();
        ctx::set(w, engine, ON, true);
        (engine, tank)
    }
}

/// `CalcSailsForces`: a lowered sail drives the boat along the sail's forward (+z).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_lowered_sail_drives_the_boat() {
    let mut b = built(2);
    b.run(240);
    let from = b.position(b.boat);
    ctx::set(b.sim.world_mut(), b.sail, RESERVED3, true);
    b.run(160);
    let to = b.position(b.boat);
    assert!(to.z - from.z > 8.0, "sailed from {from:?} to {to:?}");
    assert!((to.x - from.x).abs() < (to.z - from.z) / 4.0, "ahead: {from:?} to {to:?}");
}

/// `CalcEnginesForces`: 10,000 N ahead, half of it astern; `fuelPerSec` 0.4.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn an_engine_drives_the_boat_ahead_and_astern() {
    let mut b = built(2);
    let (engine, tank) = b.with_engine(100);
    b.run(80);
    let ahead = b.speed();
    assert!(ahead > 2.0, "{ahead}");
    let left = b.sim.world().get::<LootInventory>(tank).unwrap().0.items[0].amount;
    assert_eq!(left, 99, "80 steps: one item on the 41st");
    ctx::set(b.sim.world_mut(), engine, crate::deployable::small_engine::IN_REVERSE, true);
    b.run(160);
    assert!(b.speed() < -1.0 && b.speed() > -ahead, "{} after {ahead}", b.speed());
}

/// `OnAnchoredChanged`: neither engine nor rudder moves the boat, 100 t heavy, until the anchor is up.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_lowered_anchor_holds_the_boat() {
    use crate::vehicle::player_boat_anchored::{ANCHORED_MASS, on_anchored_changed};
    let mut b = built(2);
    let (_, tank) = b.with_engine(100);
    let at = b.position(b.boat);
    let w = b.sim.world_mut();
    let anchor = crate::entity::spawn::create_entity(w, ANCHOR, Vec3::new(at.x, at.y + 0.6, at.z), Vec3::ZERO).unwrap();
    crate::children::parenting::set_parent(w, anchor, Some(b.boat), 0, true, false);
    let mut turn_over = |lowered: bool, steps: u32| {
        let w = b.sim.world_mut();
        ctx::set(w, anchor, crate::deployable::anchor::LOWERED, lowered);
        on_anchored_changed(w, b.boat);
        let from = b.position(b.boat);
        let spin = b.steered(1.0).0;
        b.run(steps);
        let to = b.position(b.boat);
        ((to.x - from.x).hypot(to.z - from.z), spin, b.sim.world().non_send::<Scene>().world.mass_frame(b.body()).mass)
    };
    let (moved, spin, mass) = turn_over(true, 80);
    assert!(moved < 0.5 && spin.abs() < 0.01, "moved {moved}, turned at {spin}");
    assert_eq!(mass, 1.0 / (1.0 / ANCHORED_MASS));
    let (moved, spin, mass) = turn_over(false, 80);
    assert!(moved > 8.0 && spin < -0.01, "moved {moved}, turned at {spin}");
    assert_eq!(mass, 1.0 / (1.0 / 1000.0));
    let left = b.sim.world().get::<LootInventory>(tank).unwrap().0.items[0].amount;
    assert_eq!(left, 97, "160 steps: none while anchored");
}

/// `RudderTorque` alone, no sail down.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_turned_wheel_turns_the_boat() {
    let mut b = built(2);
    let still = b.steered(0.0).0;
    let (left, kept) = b.steered(1.0);
    assert!(left < still - 0.01 && kept == 1.0, "against the steering: {still} to {left}");
    let right = b.steered(-1.0).0;
    assert!(right > still + 0.01, "{still} to {right}");
}

/// `BaseBoat.VehicleFixedUpdate`: no thrust and the rudder in its deadzone.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_wheel_hardly_turned_is_centred() {
    assert_eq!(built(2).steered(0.019).1, 0.0);
}

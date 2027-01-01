//! A placed entity's colliders in the PhysX scene follow what happens to it, though no step compares every entity.

use bevy_ecs::prelude::*;

use super::physx_player_boat::{FIXED, boot, one_scene};
use crate::entity::Transform;
use crate::item_physics::physx::{PhysxBody, Scene};
use crate::math::Vec3;
use crate::sim::Sim;
use crate::truth::Prefabs;
use crate::world::WorldInfo;

const FOUNDATION: &str = "assets/prefabs/building core/foundation/foundation.prefab";
const ROWBOAT: &str = "assets/content/vehicles/boats/rowboat/rowboat.prefab";
const X: f32 = -270.0;
const Z: f32 = 430.0;

struct Site {
    sim: Sim,
    floor: f32,
    block: Entity,
    steps: u32,
}

fn spawn(w: &mut World, path: &str, at: Vec3) -> Entity {
    let prefab = w.resource::<Prefabs>().id_of(path).unwrap();
    crate::entity::spawn::create_entity(w, prefab, at, Vec3::ZERO).unwrap()
}

impl Site {
    /// A foundation 6 m up, its colliders in the scene.
    fn new() -> Self {
        let mut sim = boot();
        let w = sim.world_mut();
        let floor = w.resource::<WorldInfo>().height.height(X, Z) + 6.0;
        let block = spawn(w, FOUNDATION, Vec3::new(X, floor, Z));
        let mut site = Self { sim, floor, block, steps: 0 };
        site.run(4);
        assert!(site.solid(X), "no floor in the scene");
        site
    }

    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.steps += 1;
            self.sim.step(FIXED * self.steps, Vec::new());
        }
    }

    /// Whether something in the scene stops a ray at the floor's height at `x`.
    fn solid(&self, x: f32) -> bool {
        let s = self.sim.world().get_non_send::<Scene>().unwrap();
        s.world.raycast([x + 1.0, self.floor + 2.0, Z + 1.0], [0.0, -1.0, 0.0], 3.0).is_some()
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_moved_floor_is_solid_where_it_went() {
    let _lock = one_scene();
    let mut s = Site::new();
    s.sim.world_mut().get_mut::<Transform>(s.block).unwrap().position.x += 20.0;
    s.run(2);
    assert_eq!([s.solid(X), s.solid(X + 20.0)], [false, true]);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn an_entity_is_solid_again_once_it_has_no_body() {
    let _lock = one_scene();
    let mut s = Site::new();
    s.sim.world_mut().entity_mut(s.block).insert(PhysxBody::Left);
    s.run(2);
    assert!(!s.solid(X), "a body's own colliders are no statics");
    s.sim.world_mut().entity_mut(s.block).remove::<PhysxBody>();
    s.run(2);
    assert!(s.solid(X), "still without colliders");
}

/// A barrel is a hollow mesh around a capsule whose `excludeLayers` holds every body's layer: vanilla's ram, spawned into
/// one, touches the mesh alone (out/botfarm/siege-overlap-v1).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_barrels_inner_capsule_pushes_no_vehicle_out() {
    let _lock = one_scene();
    let mut s = Site::new();
    spawn(s.sim.world_mut(), "assets/bundled/prefabs/radtown/loot_barrel_1.prefab", Vec3::new(X, s.floor, Z));
    s.run(4);
    let px = &mut s.sim.world_mut().get_non_send_mut::<Scene>().unwrap().world;
    let mut small = rsf_physx::Shape::new(rsf_physx::Shape::BOX, 0.05, 0.05, 0.05);
    small.layer = 15;
    let body = rsf_physx::Body { body_flags: 0, compute_mass: 1, linear_damping: 0.0, ..rsf_physx::Body::kinematic() };
    let from = [X + 0.1, s.floor + 0.6, Z];
    let id = px.add_dynamic([from[0], from[1], from[2], 0.0, 0.0, 0.0, 1.0], &[small], &body).unwrap();
    for _ in 0..4 {
        px.step(0.0625);
    }
    let p = px.state(id).p;
    assert!((p[0] - from[0]).abs() < 0.001 && p[1] < from[1] - 0.1, "it falls inside the barrel: {from:?} -> {p:?}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn what_is_parented_to_a_boat_leaves_the_scene() {
    let _lock = one_scene();
    let mut s = Site::new();
    let boat = spawn(s.sim.world_mut(), ROWBOAT, Vec3::new(X + 30.0, s.floor, Z));
    s.run(4);
    assert!(s.solid(X), "the boat took what isn't its own");
    crate::children::parenting::set_parent(s.sim.world_mut(), s.block, Some(boat), 0, true, false);
    s.run(2);
    assert!(!s.solid(X), "a child's colliders are its boat's");
}

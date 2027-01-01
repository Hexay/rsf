//! A workcart under way into a modular car and a horse left standing on the rails (`CompleteTrain.ApplyCollisions`,
//! `GroundVehicle.ProcessCollision`, the front hurt trigger).

use bevy_ecs::prelude::Entity;

use super::train_drive::{Driver, aboard};
use crate::combat::state::health;
use crate::entity::bounds::{rotation_of, world_frame};
use crate::math::Vec3;
use crate::truth::trains::TrainTracks;
use crate::vehicle::engine::train_signal::TrackUser;
use crate::vehicle::engine::train_track::{move_along, Request, point_and_tangent_world};

const CAR: &str = "assets/content/vehicles/modularcar/admin_prefabs/2_modules/car_2mod_01.prefab";
const HORSE: &str = "assets/content/vehicles/horse/ridablehorse.prefab";

fn healths(d: &mut Driver, e: Entity) -> Vec<f32> {
    let w = d.h.sim.world_mut();
    if w.get_entity(e).is_err() {
        return Vec::new();
    }
    let modules = crate::vehicle::attached_modules::attached(w, e);
    [e].into_iter().chain(modules).map(|e| health(w, e)).collect()
}

/// A point `metres` of rail ahead of the workcart.
fn rail_ahead(d: &Driver, metres: f32) -> Vec3 {
    let w = d.h.sim.world();
    let (at, tracks) = (w.get::<TrackUser>(d.car).unwrap(), w.resource::<TrainTracks>());
    let forward = rotation_of(w, d.car).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    let to = move_along(tracks, at.spline, at.dist, forward, metres, Request::default());
    let (p, _) = point_and_tangent_world(tracks, to.spline, to.dist);
    Vec3::new(p.x, p.y + 0.3, p.z)
}

struct Hit {
    /// The train's speed as it reached the victim and a second later.
    reached: f32,
    later: f32,
    before: Vec<f32>,
    after: Vec<f32>,
    /// How far the victim was carried.
    moved: f32,
}

fn into(prefab: &str) -> Hit {
    let mut d = aboard(true, 30, 5.0, true, 100);
    d.full_ahead();
    d.hold(0, 48);
    let at = rail_ahead(&d, 30.0);
    let w = d.h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(prefab).expect(prefab);
    let e = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
    let before = healths(&mut d, e);
    let front = |d: &Driver| crate::vehicle::engine::train_move::contents(d.h.sim.world(), d.car, true);
    let mut reached = 0.0;
    for _ in 0..160 {
        reached = d.speed();
        d.hold(0, 1);
        if healths(&mut d, e) != before || !front(&d).bodies.is_empty() {
            break;
        }
    }
    d.hold(0, 16);
    let (later, after) = (d.speed(), healths(&mut d, e));
    let w = d.h.sim.world();
    let moved = if w.get_entity(e).is_ok() { (world_frame(w, e).0 - rsf_physics::v3(at.x, at.y, at.z)).length() } else { 0.0 };
    println!("\nmeasured train into {prefab}: {reached:.2} m/s, {later:.2} a second later, {before:?} to {after:?}, carried {moved:.1} m");
    Hit { reached, later, before, after, moved }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_workcart_shoves_and_damages_a_car_on_the_rails() {
    let h = into(CAR);
    assert!(h.reached > 5.0 && h.later < h.reached, "{} to {} m/s", h.reached, h.later);
    assert!(h.after.iter().sum::<f32>() < h.before.iter().sum::<f32>(), "{:?}", h.after);
    assert!(h.moved > 2.0, "carried {} m", h.moved);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_workcart_kills_a_horse_on_the_rails() {
    let h = into(HORSE);
    assert!(h.reached > 5.0, "{} m/s", h.reached);
    assert!(h.after.iter().sum::<f32>() < h.before[0], "{:?}", h.after);
}

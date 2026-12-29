//! Where a delivery drone may fly: the ground under it, the way down to a shop, the height over what is ahead.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, QueryFilter, Vec3, v3};
use rsf_unity::unity::{self, native::from_to_rotation_q, transform::transform_point};
use rsf_unity::mathf;

use super::drone_motors::to_direction_and_magnitude;
use super::drone_state::with_y;
use crate::deployable::display::vending_drone::DroneConfig;
use crate::entity::bounds::rotation_of;
use crate::physics::Physics;
use crate::vehicle::ballista::pose::entity_chain;

const DOWN: Vec3 = v3(0.0, -1.0, 0.0);
const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);
/// How far over the cruise height the look down starts.
const LOOK_DOWN: f32 = 1000.0;

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// port: DeliveryDrone.Think.GetMinimumHeight — `offset` in the drone's own space.
#[crate::probe::hit]
pub fn minimum_height(world: &World, e: Entity, offset: Vec3) -> f32 {
    crate::world::player_water::water_or_terrain_surface(world, transform_point(&entity_chain(world, e), offset))
}

/// port: DeliveryDroneConfig.FindDescentPoints — (waitPosition, descendPosition): the first of five points before
/// machine `vm` that a box from `testHeight` above reaches, else the last one, as low as the box came.
#[crate::probe::hit]
pub fn descent_points(world: &World, vm: Entity, c: &DroneConfig, current_y: f32) -> Option<(Vec3, Vec3)> {
    let phys = &world.get_resource::<Physics>()?.world;
    let (chain, rotation) = (entity_chain(world, vm), rotation_of(world, vm));
    let step = c.max_distance / 4.0;
    let mut last = None;
    for i in 0..=4u8 {
        let offset = unity::add_v(c.offset, unity::scale_v(FORWARD, step * f32::from(i)));
        let point = transform_point(&chain, offset);
        let above = unity::add_v(point, unity::scale_v(Vec3::UP, c.test_height));
        let over = with_y(above, current_y);
        let Some(hit) = phys.box_cast(above, c.half, DOWN, rotation, c.test_height, &QueryFilter::mask(c.layers)) else {
            return Some((point, over));
        };
        let down = (wide(hit.distance) - wide(c.half.y) * 2.0) as f32;
        last = Some((unity::add_v(above, unity::scale_v(DOWN, down)), over));
    }
    last
}

pub struct Heights {
    pub cruise: f32,
    pub above_obstacle: f32,
}

/// port: DeliveryDrone.Think.CalculatePreferredY — the height to cruise at from `at` with `velocity`, and
/// whether something stands in the way there.
#[crate::probe::hit]
pub fn preferred_y(world: &World, e: Entity, c: &DroneConfig, k: &Heights, (at, velocity): (Vec3, Vec3)) -> (f32, bool) {
    let phys = &world.resource::<Physics>().world;
    let filter = QueryFilter::mask(c.layers);
    let over = |y: f32, d: f32| (wide(y) + (wide(LOOK_DOWN) - wide(d)) + wide(k.above_obstacle)) as f32;
    let (direction, speed) = to_direction_and_magnitude(with_y(velocity, 0.0));
    if speed < 0.5 {
        let y = minimum_height(world, e, Vec3::ZERO) + k.cruise;
        return match phys.raycast(with_y(at, y + LOOK_DOWN), DOWN, LOOK_DOWN, &filter) {
            Some(hit) => (over(y, hit.distance), true),
            None => (y, false),
        };
    }
    let ahead = speed * 2.0;
    let ground = |z: f32| minimum_height(world, e, v3(0.0, 0.0, z));
    let (here, half_way, there) = (ground(0.0), ground(ahead / 2.0), ground(ahead));
    let y = mathf::max(mathf::max(here, half_way), there) + k.cruise;
    let turn: Quat = from_to_rotation_q(FORWARD, direction);
    let half = Vec3 { z: ahead / 2.0, ..c.half };
    let from = with_y(unity::add_v(with_y(at, y), unity::rotate(turn, v3(0.0, 0.0, half.z / 2.0))), y + LOOK_DOWN);
    // TODO(exact): box_cast is off by millimetres over this distance (known.txt, marketplace-v1#1088)
    match phys.box_cast(from, half, DOWN, turn, LOOK_DOWN, &filter) {
        Some(hit) => {
            // Ray.ClosestPoint
            let along = unity::dot_v(unity::sub_v(hit.point, from), DOWN);
            let nearest = unity::add_v(from, unity::scale_v(DOWN, along));
            (over(y, unity::distance_v(from, nearest)), true)
        }
        None => (y, false),
    }
}

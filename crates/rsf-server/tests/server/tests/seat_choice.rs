//! `BaseVehicle.GetIdealMountPoint` (`vehicle::mount_anchor::ideal_seat`): the seat a mount request takes.

use rsf_physics::{Collider, Geom, v3};

use super::car_lift_car::{COCKPIT, Rig, SEAT, spawn};
use super::damage_fixture::player;
use crate::entity::bounds::eyes_position;
use crate::entity::player::Player;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::vehicle::mount::ideal_seat;

#[test]
fn a_seat_out_of_sight_is_passed_over_for_the_next_nearest() {
    let mut r = Rig::new(false, false);
    let (me, car) = (player(&r.h, 1), r.car);
    let w = r.w();
    let (eyes, fwd) = (eyes_position(w, me), Vec3::forward_from_euler(w.get::<Player>(me).unwrap().view_angles));
    let aim = Vec3::new(eyes.x + fwd.x, eyes.y + fwd.y, eyes.z + fwd.z);
    let module = spawn(w, COCKPIT, aim, Some(car));
    let near = spawn(w, SEAT, aim, Some(module));
    let next = spawn(w, SEAT, Vec3::new(aim.x + fwd.z, aim.y, aim.z - fwd.x), Some(module));
    assert_eq!(ideal_seat(w, car, me), Some(near));

    let center = v3(eyes.x + fwd.x / 2.0, eyes.y + fwd.y / 2.0, eyes.z + fwd.z / 2.0);
    w.resource::<Physics>().world.add_dynamic(Collider { geom: Geom::Sphere { center, radius: 0.2 }, layer: 0, owner: 0, px: None });
    assert_eq!(ideal_seat(w, car, me), Some(next));
}

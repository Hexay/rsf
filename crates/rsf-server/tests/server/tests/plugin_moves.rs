//! A plugin's `transform.position` write moves the entity's colliders with it: a wall stops sight and looting
//! at its new place, and no longer at the old one (`plugins::writes`).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use rsf_plugins::{Effects, EntityWrite, WRITE_POSITION};

use super::base_fixture::WOODBOX;
use super::base_harness::{base, deploy, origin_offset};
use super::building::{aim_socket, id_of, pose};
use super::building_fixture::WALL;
use super::building_harness::{Builder, snapshot};
use super::privilege::entity;
use super::sight_walls::seen;
use crate::entity::guards::VISIBLE_MASK;
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;

fn plugin_moves(b: &mut Builder, e: Entity, to: PVec3) {
    let w = b.h.sim.world_mut();
    let net_id = w.get::<Networkable>(e).unwrap().id.0;
    let write = EntityWrite { net_id, kind: WRITE_POSITION, flags: 0, value: [to.x, to.y, to.z] };
    crate::plugins::effects::apply(w, Effects { writes: vec![write], ..Default::default() });
    assert_eq!(PVec3::from(w.get::<Transform>(e).unwrap().position), to);
}

/// Whether a line along `n` through the middle of a wall standing at `p` meets `e`.
fn met(b: &Builder, e: Entity, p: PVec3, n: PVec3) -> bool {
    let w = b.h.sim.world();
    let me = crate::entity::colliders::owner(w.get::<Networkable>(e).unwrap().id);
    let from = p + v3(0.0, 1.5, 0.0) - n;
    w.resource::<Physics>().game().trace(from, n, 0.0, 2.0, VISIBLE_MASK, None).is_some_and(|h| h.owner == me)
}

#[test]
fn a_wall_a_plugin_moves_stops_sight_and_looting_where_it_is_now() {
    let (mut b, f) = base(1.5, 0.0, 250);
    let (target, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(&b, WALL, id_of(&f), "foundation/sockets/wall-female/1", fp, fq, v3(0.0, 0.0, -1.5));
    let wall = snapshot(&b.place(held, &m), WALL).expect("wall");
    // a wall's thin side is its local x
    let (wall_at, n) = (pose(&wall).0, pose(&wall).1.rotate(v3(1.0, 0.0, 0.0)));
    let (target, wall) = (entity(&b, id_of(&target)).unwrap(), entity(&b, id_of(&wall)).unwrap());
    assert!(met(&b, wall, wall_at, n), "the wall as built");

    let feet = fp + v3(0.0, 30.0, 0.0);
    plugin_moves(&mut b, target, feet + v3(0.1, 0.8, 0.1) + n * 2.0);
    assert_eq!(seen(&mut b, target, feet), [true; 5], "nothing in between");

    let wall_to = feet + n;
    plugin_moves(&mut b, wall, wall_to);
    assert!(!met(&b, wall, wall_at, n), "the wall's collider left its old place");
    assert!(met(&b, wall, wall_to, n), "and stands at the new one");
    assert_eq!(seen(&mut b, target, feet), [false; 5], "the wall is in between");

    plugin_moves(&mut b, wall, wall_at);
    assert!(met(&b, wall, wall_at, n), "back where it was built");
    assert_eq!(seen(&mut b, target, feet), [true; 5], "and out of the way");
}

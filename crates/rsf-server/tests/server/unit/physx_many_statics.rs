//! The scene of a 4000 map: more colliders than a stock broadphase region counts (64K).

use rsf_physx::dropped::{DROPPED_LAYER, scene_cfg};
use rsf_physx::{Body, Shape, World};

fn boxed(x: f32, y: f32, z: f32) -> Shape<'static> {
    let mut s = Shape::new(Shape::BOX, x, y, z);
    s.layer = DROPPED_LAYER;
    s
}

const DROP: [f32; 7] = [0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0];

/// A crate on a floor made after `others` more statics, two seconds after its drop. `beyond`: it comes from outside the
/// broadphase's region, which takes its handle by another path than a body made inside.
fn dropped_after(others: u32, beyond: bool) -> [u32; 7] {
    let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
    for i in 0..others {
        let (x, z) = ((i % 400) as f32 * 4.0 - 800.0, (i / 400) as f32 * 4.0 + 50.0);
        w.add_static([x, 0.0, z, 0.0, 0.0, 0.0, 1.0], &[boxed(1.0, 1.0, 1.0)]).unwrap();
    }
    w.add_static([0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[boxed(10.0, 0.5, 10.0)]).unwrap();
    let body = Body { body_flags: 0, compute_mass: 1, ..Body::kinematic() };
    let start = if beyond { [20_000.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0] } else { DROP };
    let id = w.add_dynamic(start, &[boxed(0.2, 0.2, 0.2)], &body).unwrap();
    if beyond {
        w.step(0.0625);
        w.set_body_pose(id, DROP, true);
    }
    (0..32).for_each(|_| w.step(0.0625));
    // once more by its own handle: a cut one would move another collider's box
    let s = w.state(id);
    w.set_body_pose(id, [s.p[0] + 1.0, 0.5, s.p[2], 0.0, 0.0, 0.0, 1.0], true);
    (0..32).for_each(|_| w.step(0.0625));
    let s = w.state(id);
    [s.p[0], s.p[1], s.p[2], s.q[0], s.q[1], s.q[2], s.q[3]].map(f32::to_bits)
}

#[test]
fn a_floor_past_the_64k_th_collider_holds() {
    let few = dropped_after(10, false);
    assert!((f32::from_bits(few[1]) - 0.2).abs() < 0.02, "{}", f32::from_bits(few[1]));
    assert_eq!(few, dropped_after(70_000, false));
}

#[test]
fn a_body_back_from_beyond_the_region_keeps_its_own_handle() {
    let few = dropped_after(10, true);
    assert!((f32::from_bits(few[1]) - 0.2).abs() < 0.02, "{}", f32::from_bits(few[1]));
    assert_eq!(few, dropped_after(70_000, true));
}

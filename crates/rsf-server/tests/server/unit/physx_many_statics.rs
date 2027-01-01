//! The scene of a 4000 map: more colliders than a stock broadphase region counts (64K).

use rsf_physx::dropped::{DROPPED_LAYER, scene_cfg};
use rsf_physx::{Body, Shape, World};

fn boxed(x: f32, y: f32, z: f32) -> Shape<'static> {
    let mut s = Shape::new(Shape::BOX, x, y, z);
    s.layer = DROPPED_LAYER;
    s
}

/// A crate dropped on a floor made after `others` more statics, a second later; how long a later step takes.
fn dropped_after(others: u32) -> ([u32; 7], std::time::Duration) {
    let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
    for i in 0..others {
        let (x, z) = ((i % 400) as f32 * 4.0 - 800.0, (i / 400) as f32 * 4.0 + 50.0);
        w.add_static([x, 0.0, z, 0.0, 0.0, 0.0, 1.0], &[boxed(1.0, 1.0, 1.0)]).unwrap();
    }
    w.add_static([0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[boxed(10.0, 0.5, 10.0)]).unwrap();
    let body = Body { body_flags: 0, compute_mass: 1, ..Body::kinematic() };
    let id = w.add_dynamic([0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[boxed(0.2, 0.2, 0.2)], &body).unwrap();
    (0..16).for_each(|_| w.step(0.0625));
    let t = std::time::Instant::now();
    (0..16).for_each(|_| w.step(0.0625));
    let s = w.state(id);
    ([s.p[0], s.p[1], s.p[2], s.q[0], s.q[1], s.q[2], s.q[3]].map(f32::to_bits), t.elapsed() / 16)
}

#[test]
fn a_floor_past_the_64k_th_collider_holds() {
    let (few, _) = dropped_after(10);
    assert!((f32::from_bits(few[1]) - 0.2).abs() < 0.02, "{}", f32::from_bits(few[1]));
    let (many, step) = dropped_after(70_000);
    eprintln!("a step beside 70,000 statics: {step:?}");
    assert_eq!(few, many);
}

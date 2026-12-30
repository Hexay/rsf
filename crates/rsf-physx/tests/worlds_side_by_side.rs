//! Several live Worlds in one process, made, stepped and dropped on their own threads: each moves as one alone does.

use rsf_physx::dropped::{DROPPED_LAYER, scene_cfg};
use rsf_physx::vehicle::Wheel;
use rsf_physx::{Body, Shape, World};

fn boxed(x: f32, y: f32, z: f32) -> Shape<'static> {
    let mut s = Shape::new(Shape::BOX, x, y, z);
    s.layer = DROPPED_LAYER;
    s
}

/// Where a pile of tumbling hulls and boxes lies after `steps`, bit for bit.
fn pile(steps: u32) -> Vec<[u32; 7]> {
    let mut w = World::new(&scene_cfg([u32::MAX; 32])).expect("a World beside others");
    w.add_static([0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[boxed(10.0, 0.5, 10.0)]).unwrap();
    let body = Body { body_flags: 0, compute_mass: 1, linear_damping: 0.1, angular_damping: 0.1, ..Body::kinematic() };
    let points: Vec<f32> = (0..8u8).flat_map(|i| [0, 1, 2].map(|a| if i >> a & 1 == 0 { -0.2 } else { 0.25 })).collect();
    let mut ids = Vec::new();
    for i in 0..12u8 {
        let mut hull = Shape::new(Shape::CONVEX, 0.0, 0.0, 0.0);
        (hull.layer, hull.nverts) = (DROPPED_LAYER, 8);
        let shape = if i % 2 == 0 { boxed(0.2, 0.1, 0.3) } else { hull.mesh(&points, &[]) };
        ids.push(w.add_dynamic([0.05 * f32::from(i), 0.5 + 0.6 * f32::from(i), 0.0, 0.5, 0.5, 0.5, 0.5], &[shape], &body).unwrap());
    }
    for _ in 0..steps {
        w.step(0.0625);
        w.touches();
    }
    ids.iter().map(|&id| w.state(id)).map(|s| [s.p[0], s.p[1], s.p[2], s.q[0], s.q[1], s.q[2], s.q[3]].map(f32::to_bits)).collect()
}

#[test]
fn a_world_moves_the_same_beside_others() {
    let lengths = [16, 40, 80, 24];
    let alone = lengths.map(pile);
    std::thread::scope(|s| {
        for t in 0..4usize {
            let alone = &alone;
            s.spawn(move || {
                for round in 0..8 {
                    let k = (t + round) % lengths.len();
                    assert_eq!(pile(lengths[k]), alone[k], "thread {t} round {round}");
                }
            });
        }
    });
}

#[test]
fn a_vehicle_outlives_another_worlds_end() {
    let wheel = |x: f32| Wheel {
        radius: 0.5, width: 0.1, mass: 25.0, moi: 3.0, damping: 0.25, spring: 20500.0, damper: 2500.0, max_compression: 0.25, max_droop: 0.125,
        sprung_mass: 25.0, centre: [x, -0.3, 0.0], susp_dir: [0.0, -1.0, 0.0], susp_app: [x, -0.3, 0.0], tire_app: [x, -0.3, 0.0], layer_mask: 1,
    };
    let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
    let body = Body { body_flags: 0, compute_mass: 1, ..Body::kinematic() };
    let car = w.add_dynamic([0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[boxed(1.0, 0.3, 2.0)], &body).unwrap();
    drop(World::new(&scene_cfg([u32::MAX; 32])).expect("a second World"));
    let mut v = w.vehicle(car, &[wheel(-0.8), wheel(0.8)], 0, 0).expect("vehicle");
    w.vehicle_step(&mut v, 0.0625, [0.0, -9.81, 0.0], None);
    w.step(0.0625);
    assert!(w.state(car).p[1] < 1.0, "it falls");
}

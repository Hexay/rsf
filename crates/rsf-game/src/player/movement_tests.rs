use super::*;
use crate::player::collide::RADIUS;
use rsf_physics::layers::layer;
use rsf_physics::terrain::SHORT_2_FLOAT;
use rsf_physics::{Collider, Geom, Obb, Quat, Terrain};

const RES: usize = 65;
const SIZE: u32 = 128;

/// A 128 m terrain whose height is `h(x, z)` (world metres, origin at the centre).
fn terrain(h: impl Fn(f32, f32) -> f32) -> Terrain {
    let spacing = SIZE as f32 / (RES - 1) as f32;
    let mut v = Vec::with_capacity(RES * RES);
    for row in 0..RES {
        for col in 0..RES {
            let (x, z) = (
                col as f32 * spacing - SIZE as f32 / 2.0,
                row as f32 * spacing - SIZE as f32 / 2.0,
            );
            v.push(((h(x, z) + 500.0) / (1000.0 * SHORT_2_FLOAT)).round() as i16);
        }
    }
    match Terrain::new(SIZE, v.clone(), &v) {
        Some(t) => t,
        None => panic!("bad test terrain"),
    }
}

fn wall(center: Vec3, half: Vec3) -> Collider {
    Collider {
        geom: Geom::Box(Obb {
            center,
            rotation: Quat::IDENTITY,
            half,
        }),
        layer: layer::WORLD,
        owner: 0,
        px: None,
    }
}

fn run(world: &PhysicsWorld, body: &mut Body, intent: Intent, seconds: f32) -> f32 {
    let mut top_speed: f32 = 0.0;
    for _ in 0..(seconds * 60.0) as u32 {
        advance_body(world, body, &intent, 1.0 / 60.0);
        top_speed = top_speed.max(body.velocity.x.hypot(body.velocity.z));
    }
    top_speed
}

fn forward(sprint: bool) -> Intent {
    Intent {
        axes: [0.0, 1.0],
        sprint,
        ..Intent::default()
    }
}

#[test]
fn walks_and_sprints_on_flat_ground_at_antihack_speeds() {
    let world = PhysicsWorld::new(Some(terrain(|_, _| 0.0)), Vec::new());
    let mut body = Body::at(v3(0.0, 0.0, 0.0));
    let top = run(&world, &mut body, forward(false), 1.0);
    assert!(body.grounded && body.feet.y.abs() < 0.01, "{body:?}");
    assert!((top - WALK_SPEED).abs() < 1e-3, "walk {top}");
    assert!(body.feet.z > 2.6 && body.feet.z < WALK_SPEED, "{body:?}");
    let top = run(&world, &mut body, forward(true), 1.0);
    assert!(
        top <= SPRINT_SPEED + 1e-3 && top > SPRINT_SPEED - 1e-2,
        "sprint {top}"
    );
    let crouch = Intent {
        crouch: true,
        ..forward(true)
    };
    let top = run(&world, &mut body, crouch, 1.0);
    assert!(body.ducking > 0.99 && body.model_flags(false) & model_flags::DUCKED != 0);
    let last = body.velocity.x.hypot(body.velocity.z);
    assert!((last - DUCK_SPEED).abs() < 1e-3, "duck {last} (top {top})");
}

#[test]
fn a_wall_stops_the_capsule() {
    let w = wall(v3(0.0, 1.0, 5.5), v3(4.0, 2.0, 0.5));
    let world = PhysicsWorld::new(Some(terrain(|_, _| 0.0)), vec![w]);
    let mut body = Body::at(v3(0.0, 0.0, 0.0));
    run(&world, &mut body, forward(true), 3.0);
    assert!(
        body.feet.z < 5.0 - RADIUS + 0.01,
        "passed into the wall: {body:?}"
    );
    assert!(body.feet.z > 5.0 - RADIUS - 0.1, "stopped short: {body:?}");
    // Sliding: pushing diagonally into it still moves along it.
    let diagonal = Intent {
        axes: [1.0, 1.0],
        ..Intent::default()
    };
    let x0 = body.feet.x;
    run(&world, &mut body, diagonal, 1.0);
    assert!(
        body.feet.x > x0 + 1.5 && body.feet.z < 5.0 - RADIUS + 0.01,
        "{body:?}"
    );
}

#[test]
fn jump_arc_stays_inside_the_flyhack_budget_and_lands() {
    let world = PhysicsWorld::new(Some(terrain(|_, _| 0.0)), Vec::new());
    let mut body = Body::at(v3(0.0, 0.0, 0.0));
    let jump = Intent {
        jump: true,
        ..Intent::default()
    };
    advance_body(&world, &mut body, &jump, 1.0 / 60.0);
    assert!(!body.grounded && body.jumped);
    let (mut apex, mut air) = (0.0f32, 1.0f32 / 60.0);
    while !body.grounded && air < 3.0 {
        advance_body(&world, &mut body, &Intent::default(), 1.0 / 60.0);
        apex = apex.max(body.feet.y);
        air += 1.0 / 60.0;
    }
    assert!((apex - 1.2).abs() < 0.1, "apex {apex}");
    assert!(apex < JUMP_BUDGET, "apex {apex}");
    assert!(
        body.grounded && !body.jumped && body.feet.y.abs() < 0.01,
        "{body:?}"
    );
    assert!((air - 0.63).abs() < 0.1, "air time {air}");
}

/// `BasePlayer.GetJumpHeight` 1.5 + `flyhack_forgiveness_vertical` 1.
const JUMP_BUDGET: f32 = 2.5;

#[test]
fn ground_snap_follows_a_slope_up_and_down() {
    let slope = 20f32.to_radians().tan();
    let world = PhysicsWorld::new(Some(terrain(|x, _| x * slope)), Vec::new());
    let start = v3(-40.0, -40.0 * slope, 0.0);
    let mut body = Body::at(start);
    let east = Intent {
        axes: [0.0, 1.0],
        yaw: 90.0,
        ..Intent::default()
    };
    let mut worst: f32 = 0.0;
    for (yaw, frames) in [(90.0, 600), (270.0, 600)] {
        let intent = Intent { yaw, ..east };
        for _ in 0..frames {
            advance_body(&world, &mut body, &intent, 1.0 / 60.0);
            assert!(body.grounded, "left the ground at {body:?}");
            worst = worst.max((body.feet.y - body.feet.x * slope).abs());
        }
    }
    assert!(worst < 0.08, "feet off the slope by {worst}");
}

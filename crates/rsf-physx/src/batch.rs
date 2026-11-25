//! Scene-history knobs for the stage-10 probes (docs/archive/physx/physx-stage10.md): the parts of a body's
//! result that depend on other actors in the scene, not on the body itself.

use crate::{Body, Shape, World};

/// Adds `n` never-sleeping boxes, each resting on its own static box far from the case. PhysX 4.1
/// solves small islands together and packs four independent contact pairs into one SIMD block
/// (DyContactPrep4), whose arithmetic differs from the one-pair path.
/// `RSF_PARTNER_TILT` (radians about z) tilts each partner's ground, so its lane holds a
/// different manifold (fewer points, other impulses).
pub fn add_partners(world: &mut World, n: u32) -> Result<(), String> {
    let tilt: f32 = std::env::var("RSF_PARTNER_TILT").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let (s, c) = (tilt * 0.5).sin_cos();
    // `RSF_PARTNER_ITERS=p,v`: the partners' solver iterations (a task runs its bodies' maximum).
    let iters: Vec<u32> = std::env::var("RSF_PARTNER_ITERS").unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect();
    for i in 0..n {
        let x = 5000.0 + 4.0 * i as f32;
        world.add_static([x, 5000.0, 5000.0, 0.0, 0.0, s, c], &[Shape::new(Shape::BOX, 1.0, 0.5, 1.0)])?;
        let mut body = Body { sleep_threshold: 0.0, body_flags: 0, inertia: [0.1; 3], ..Body::kinematic() };
        if let [p, v] = iters[..] {
            (body.pos_iters, body.vel_iters) = (p, v);
        }
        world.add_dynamic([x, 5000.6, 5000.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 0.2, 0.1, 0.2)], &body)?;
    }
    Ok(())
}

/// Island-manager history: `n` boxes land on statics far away, rest two steps (so their contact
/// managers, edges and broadphase handles exist), then all leave. Later pairs then take
/// recycled edge and element indices, as in vanilla's long-running scene.
pub fn churn(world: &mut World, n: u32, dt: f32) -> Result<(), String> {
    let mut made = Vec::new();
    for i in 0..n {
        let x = -6000.0 - 4.0 * i as f32;
        made.push((world.add_static([x, 5000.0, 5000.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 1.0, 0.5, 1.0)])?, 0));
        let body = Body { body_flags: 0, inertia: [0.1; 3], ..Body::kinematic() };
        made.push((world.add_dynamic([x, 5000.6, 5000.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 0.2, 0.1, 0.2)], &body)?, 1));
    }
    if n > 0 {
        world.step(dt);
        world.step(dt);
    }
    for (id, dynamic) in made {
        if dynamic == 1 { world.remove_dynamic(id) } else { world.remove_static(id) }
    }
    Ok(())
}

/// Adds `n` placeholder statics, to be released by `free_ids` once the case body holds a higher
/// RigidSim ID. Later bodies then reuse the lower IDs, which decides a dynamic pair's body order.
pub fn hold_ids(world: &mut World, n: u32) -> Result<Vec<u32>, String> {
    (0..n).map(|i| world.add_static([-5000.0 - 4.0 * i as f32, 5000.0, 5000.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 0.1, 0.1, 0.1)])).collect()
}

pub fn free_ids(world: &mut World, held: Vec<u32>) {
    for id in held {
        world.remove_static(id);
    }
}

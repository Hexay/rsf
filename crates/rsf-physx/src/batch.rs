//! Scene-history knobs for the stage-10 probes (research/physx-stage10.md): the parts of a body's
//! result that depend on other actors in the scene, not on the body itself.

use crate::{Body, Shape, World};

/// Adds `n` never-sleeping boxes, each resting on its own static box far from the case. PhysX 4.1
/// solves small islands together and packs four independent contact pairs into one SIMD block
/// (DyContactPrep4), whose arithmetic differs from the one-pair path.
pub fn add_partners(world: &mut World, n: u32) -> Result<(), String> {
    for i in 0..n {
        let x = 5000.0 + 4.0 * i as f32;
        world.add_static([x, 5000.0, 5000.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 1.0, 0.5, 1.0)])?;
        let body = Body { sleep_threshold: 0.0, body_flags: 0, inertia: [0.1; 3], ..Body::kinematic() };
        world.add_dynamic([x, 5000.6, 5000.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 0.2, 0.1, 0.2)], &body)?;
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

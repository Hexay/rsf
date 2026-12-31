//! A pedal bike's driver as its `HumanFuelSystem`'s fuel (metabolism), and a body's pitch.

use bevy_ecs::prelude::*;

use crate::metabolism::Metabolism;

use crate::vehicle::driver;

/// The driver's `[calories, hydration]` as `(value, Fraction())`.
pub fn food(world: &mut World, vehicle: Entity) -> Option<[(f32, f32); 2]> {
    let p = driver(world, vehicle)?;
    let m = world.get::<Metabolism>(p)?;
    Some([(m.calories.value, m.calories.fraction()), (m.hydration.value, m.hydration.fraction())])
}

/// `Subtract` on the driver's calories and hydration: each `(before, after)`.
pub fn eat(world: &mut World, vehicle: Entity, calories: f32, hydration: f32) -> Option<[(f32, f32); 2]> {
    let p = driver(world, vehicle)?;
    let mut m = world.get_mut::<Metabolism>(p)?;
    let (c, h) = (m.calories.value, m.hydration.value);
    m.calories.subtract(calories);
    m.hydration.subtract(hydration);
    Some([(c, m.calories.value), (h, m.hydration.value)])
}

/// `transform.localEulerAngles.x` of a root body.
/// Gotcha: Unity leaves a tiny negative angle negative; + 360 would round it away.
pub fn pitch(world: &World, e: Entity) -> f32 {
    crate::math::unity::euler_angles(crate::entity::bounds::world_frame(world, e).1).x
}

//! A pedal bike's driver as its `HumanFuelSystem`'s fuel (metabolism), and a body's pitch.

use bevy_ecs::prelude::*;

use crate::metabolism::Metabolism;

/// `GetDriver()` of `vehicle`.
fn driver(world: &mut World, vehicle: Entity) -> Option<Entity> {
    let seats = super::car::seats(world, vehicle);
    let seat = seats.into_iter().find(|&s| super::car::is_driver_seat(world, s))?;
    crate::vehicle::mount::mounted_on(world, seat)
}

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

/// `transform.localEulerAngles.x` of a root body: Unity's `asin(2(wx − yz))` in [0, 360).
pub fn pitch(world: &World, e: Entity) -> f32 {
    let (_, q) = crate::entity::bounds::world_frame(world, e);
    let s = (2.0 * (f64::from(q.w) * f64::from(q.x) - f64::from(q.y) * f64::from(q.z))).clamp(-1.0, 1.0);
    let x = s.asin().to_degrees() as f32;
    if x < 0.0 { x + 360.0 } else { x }
}

//! The vector harness's invokers of cargo ship ports that take the `CargoShip` (seeded by `Load`
//! from the vector's save).

use bevy_ecs::prelude::{Entity, World};

use super::CargoShip;
use crate::probe::V;
use crate::vector::{Cx, FromProbe, Json, Vector};

/// `harbor::finished_docking` on `this`'s ship.
pub fn has_finished_docking(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let s = world.get::<CargoShip>(e).ok_or("no CargoShip")?;
    let r = super::harbor::finished_docking(world, s);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

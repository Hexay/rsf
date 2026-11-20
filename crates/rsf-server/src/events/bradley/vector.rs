//! The vector harness's view of a Bradley (crate::vector): `currentPath` by vanilla name, and the
//! invokers of ports that take the `Bradley`.

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use super::Bradley;
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector};

/// `movement::has_path` on `this`'s `Bradley`.
pub fn has_path(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let r = super::movement::has_path(world.get::<Bradley>(e).ok_or("no Bradley")?);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

fn path_json(b: &Bradley) -> V {
    V::Json(Json::Array(b.path.iter().map(|p| V::Floats(vec![p.x, p.y, p.z]).json()).collect()))
}

fn set_path(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let pts = v.as_array().ok_or("not a list")?;
    let path = pts.iter().map(|p| Vec3::from_value(p).ok_or_else(|| format!("can't decode {p}"))).collect::<Result<_, _>>()?;
    w.get_mut::<Bradley>(e).ok_or("no Bradley")?.path = path;
    Ok(())
}

inventory::submit! {
    crate::watch::Field { path: "currentPath", read: |w, e| w.get::<Bradley>(e).map(path_json), set: Some(set_path) }
}

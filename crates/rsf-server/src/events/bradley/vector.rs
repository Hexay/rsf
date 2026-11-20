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

/// `initialize` on `this`'s `Bradley` at its current pose.
pub fn initialize(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let mut b = world.get::<Bradley>(e).ok_or("no Bradley")?.clone();
    b.pos = crate::entity::bounds::position(world, e).unwrap_or(b.pos);
    super::initialize(world, e, &mut b);
    world.entity_mut(e).insert(b);
    Ok(crate::vector::ret_json(world, None))
}

fn vec_json(p: Vec3) -> V {
    V::Floats(vec![p.x, p.y, p.z])
}

fn set_vec(w: &mut World, e: Entity, v: &Json, f: fn(&mut Bradley) -> &mut Vec3) -> Result<(), String> {
    let p = Vec3::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    *f(w.get_mut::<Bradley>(e).ok_or("no Bradley")?.into_inner()) = p;
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "destination",
        read: |w, e| w.get::<Bradley>(e).map(|b| vec_json(b.destination)),
        set: Some(|w, e, v| set_vec(w, e, v, |b| &mut b.destination)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "finalDestination",
        read: |w, e| w.get::<Bradley>(e).map(|b| vec_json(b.final_destination)),
        set: Some(|w, e, v| set_vec(w, e, v, |b| &mut b.final_destination)),
    }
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

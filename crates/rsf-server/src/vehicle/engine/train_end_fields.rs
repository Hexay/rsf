//! What a `CompleteTrain`'s own two collision triggers are (the vector bench's post): a car's at each end; a car's body.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::train_sets::{Car, car, car_mut, set_of};
use crate::probe::V;
use crate::vector::Leaf;

/// The car at that end of `e`'s train and which of its two triggers faces out.
fn end(w: &World, e: Entity, i: usize) -> Option<(Entity, usize)> {
    set_of(w, e).map(|s| super::train_tick::ends(w, &s.cars)[i]).map(|(c, front)| (c, usize::from(!front)))
}

/// Only an empty list: a `Rigidbody` is recorded without its entity.
fn bodies(w: &World, e: Entity, i: usize) -> Option<V> {
    let (c, side) = end(w, e, i)?;
    none(car(w, c)?.contents[side].bodies.is_empty())
}

fn none(empty: bool) -> Option<V> {
    empty.then(|| V::Json(Value::Array(Vec::new())))
}

/// As [`bodies`]: a `Collider` is recorded without its entity too.
fn statics(w: &World, e: Entity, i: usize) -> Option<V> {
    let (c, side) = end(w, e, i)?;
    none(car(w, c)?.contents[side].statics.is_empty())
}

fn held(w: &World, e: Entity, i: usize, read: impl FnOnce(&Car, usize) -> V) -> Option<V> {
    let (c, side) = end(w, e, i)?;
    car(w, c).map(|c| read(c, side))
}

/// A car's whole kinematic `rigidBody`: where its transform stands (`rigidBody.position`, `.rotation`), or asleep.
fn body(w: &World, e: Entity) -> Option<V> {
    let at = |path: &str| crate::vector::fields::read(w, e, path);
    let still = V::from(rsf_physics::Vec3::ZERO).json();
    Some(V::Json(serde_json::json!({
        "angularVelocity": still,
        "isKinematic": true,
        "linearVelocity": still,
        "position": at("rigidBody.position")?,
        "rotation": at("rigidBody.rotation")?,
        "sleeping": car(w, e)?.asleep,
    })))
}

fn set_body(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let asleep = v.get("sleeping").and_then(Value::as_bool).ok_or("rigidBody.sleeping not recorded")?;
    car_mut(w, e).ok_or(crate::vector::fields::UNMODELLED)?.asleep = asleep;
    Ok(())
}
crate::probe::inventory::submit! { crate::watch::Field { path: "rigidBody", read: body, set: Some(set_body) } }

macro_rules! end_fields {
    ($($name:literal => $read:expr;)*) => {$(
        end_fields!(@ concat!("completeTrain.frontCollisionTrigger.", $name), 0, $read);
        end_fields!(@ concat!("completeTrain.rearCollisionTrigger.", $name), 1, $read);
    )*};
    (@ $path:expr, $i:literal, $read:expr) => {
        crate::probe::inventory::submit! { crate::watch::Field { path: $path, read: |w, e| $read(w, e, $i), set: None } }
    };
}

end_fields! {
    "owner" => |w, e, i| end(w, e, i).map(|(c, _)| V::ent(w, c));
    "trainContents" => |w, e, i| held(w, e, i, |c, side| c.contents[side].trains.to_v(w));
    "otherRigidbodyContents" => bodies;
    "staticContents" => statics;
    "HasAnyStaticContents" => |w, e, i| held(w, e, i, |c, side| V::Bool(!c.contents[side].statics.is_empty()));
}

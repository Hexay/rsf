//! The vector harness's view of a turret (crate::vector): `Brain` fields by vanilla name, and
//! the invokers of ports that take the `Brain` (taken out of the entity, or read in place).

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use super::{Brain, with_brain};
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector};

/// `aim::idle_tick`'s invoker: `this`'s `Brain` taken out, the tick run, put back.
pub fn idle_tick(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (e, dt) = {
        let mut cx = Cx::new(world, v);
        (Entity::from_probe(&mut cx, "this")?, f32::from_probe(&mut cx, "dt")?)
    };
    with_brain(world, e, |w, b| super::aim::idle_tick(w, e, b, dt)).ok_or("no Brain")?;
    Ok(None)
}

fn this(world: &World, v: &Vector) -> Result<Entity, String> {
    Entity::from_probe(&mut Cx::new(world, v), "this")
}

/// `is_being_controlled` on `this`'s `Brain`.
pub fn is_being_controlled(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let r = super::is_being_controlled(brain(world, e).ok_or("no Brain")?);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

/// `weapon::gun` on `this`'s `Brain`: `TryGetAttachedWeapon`'s bool.
pub fn try_get_attached_weapon(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let r = super::weapon::gun(world, brain(world, e).ok_or("no Brain")?).is_some();
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

fn brain(w: &World, e: Entity) -> Option<&Brain> {
    super::brain(w, e)
}

fn set<T: FromValue>(w: &mut World, e: Entity, v: &Json, f: impl FnOnce(&mut Brain, T)) -> Result<(), String> {
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    f(&mut *super::brain_mut(w, e).ok_or("no Brain")?, x);
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "nextIdleAimTime",
        read: |w, e| brain(w, e).map(|b| V::F64(b.next_idle_aim)),
        set: Some(|w, e, v| set(w, e, v, |b, t: f64| b.next_idle_aim = t)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "targetAimDir",
        read: |w, e| brain(w, e).map(|b| V::from(b.target_aim_dir)),
        set: Some(|w, e, v| set(w, e, v, |b, d: Vec3| b.target_aim_dir = d)),
    }
}

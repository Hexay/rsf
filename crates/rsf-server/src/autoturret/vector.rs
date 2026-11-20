//! The vector harness's view of a turret (crate::vector): `Brain` fields by vanilla name, and
//! the `IdleTick` invoker (the port takes the `Brain` out of the entity).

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

fn brain(w: &World, e: Entity) -> Option<&Brain> {
    w.get::<Brain>(e)
}

fn set<T: FromValue>(w: &mut World, e: Entity, v: &Json, f: impl FnOnce(&mut Brain, T)) -> Result<(), String> {
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    f(&mut *w.get_mut::<Brain>(e).ok_or("no Brain")?, x);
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

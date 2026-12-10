//! A gun as vector state: `pitchClamp`/`yawClamp`/`runBoundsChecks` `pre` fields and the `Gun`
//! param. The fields live on the shared prefab [`Def`], so a set gives this gun its own copy.

use std::sync::Arc;

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::Gun;
use crate::probe::V;
use crate::truth::ballista_fields::GunFields;

fn set_fields(w: &mut World, e: Entity, f: impl FnOnce(&mut GunFields)) -> Result<(), String> {
    let mut g = w.get_mut::<Gun>(e).ok_or("no Gun")?;
    let mut def = (*g.def).clone();
    f(&mut def.fields);
    g.def = Arc::new(def);
    Ok(())
}

fn read_clamp(w: &World, e: Entity, yaw: bool) -> Option<V> {
    let f = &w.get::<Gun>(e)?.def.fields;
    let (lo, hi) = if yaw { f.yaw_clamp } else { f.pitch_clamp };
    Some(V::from([lo, hi]))
}

fn set_clamp(w: &mut World, e: Entity, v: &Value, yaw: bool) -> Result<(), String> {
    let f = |i: usize| v.get(i).and_then(rsf_vectors::format::f32_of).ok_or_else(|| format!("not a Vector2: {v}"));
    let pair = (f(0)?, f(1)?);
    set_fields(w, e, |f| *(if yaw { &mut f.yaw_clamp } else { &mut f.pitch_clamp }) = pair)
}

fn set_bounds_checks(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let on = v.as_bool().ok_or_else(|| format!("not a bool: {v}"))?;
    set_fields(w, e, |f| f.run_bounds_checks = on)
}

crate::probe::inventory::submit! {
    crate::watch::Field { path: "pitchClamp", read: |w, e| read_clamp(w, e, false), set: Some(|w, e, v| set_clamp(w, e, v, false)) }
}
crate::probe::inventory::submit! {
    crate::watch::Field { path: "yawClamp", read: |w, e| read_clamp(w, e, true), set: Some(|w, e, v| set_clamp(w, e, v, true)) }
}
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "runBoundsChecks",
        read: |w, e| w.get::<Gun>(e).map(|g| V::Bool(g.def.fields.run_bounds_checks)),
        set: Some(set_bounds_checks),
    }
}

/// A port's `gun: &Gun` param: the host's, after `pre` (the sets above included) is applied.
impl crate::vector::FromProbe for Gun {
    fn from_probe(cx: &mut crate::vector::Cx, _: &str) -> Result<Self, String> {
        cx.world.get::<Gun>(cx.host()?).cloned().ok_or_else(|| "this: no Gun".into())
    }
}

/// `gun: &mut Gun`'s write-back, for the post-state compare.
impl crate::vector::ToWorld for Gun {
    fn put(self, world: &mut World, v: &crate::vector::Vector) -> Result<(), String> {
        let e = crate::vector::host(world, v)?;
        *world.get_mut::<Gun>(e).ok_or("this: no Gun")? = self;
        Ok(())
    }
}

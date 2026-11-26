//! `LivestockAnimal`'s probation fields as vector `pre`/`post` paths (`watch::Field`); the
//! acquaintances themselves travel in the save.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::familiarity::{Familiarity, current, state};
use crate::probe::V;

type Pick = fn(&mut Familiarity) -> &mut f32;

fn read(w: &World, e: Entity, pick: Pick) -> Option<V> {
    super::lifecycle::is_livestock(w, e).then(|| V::F32(*pick(&mut current(w, e))))
}

fn set(w: &mut World, e: Entity, v: &Value, pick: Pick) -> Result<(), String> {
    let x = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
    *pick(&mut state(w, e).ok_or("no livestock")?.into_inner()) = x;
    Ok(())
}

fn seconds(f: &mut Familiarity) -> &mut f32 {
    f.probation_mut().1
}
fn since_credited(f: &mut Familiarity) -> &mut f32 {
    f.probation_mut().2
}
fn credited(f: &mut Familiarity) -> &mut f32 {
    f.probation_mut().3
}

crate::probe::inventory::submit! { crate::watch::Field { path: "probation.userId",
    read: |w, e| super::lifecycle::is_livestock(w, e).then(|| V::Id(*current(w, e).probation_mut().0)),
    set: Some(|w, e, v| {
        let u = v.as_u64().ok_or("not a user id")?;
        *state(w, e).ok_or("no livestock")?.probation_mut().0 = u;
        Ok(())
    }) } }
crate::probe::inventory::submit! { crate::watch::Field { path: "probation.seconds",
    read: |w, e| read(w, e, seconds), set: Some(|w, e, v| set(w, e, v, seconds)) } }
crate::probe::inventory::submit! { crate::watch::Field { path: "probation.sinceCredited",
    read: |w, e| read(w, e, since_credited), set: Some(|w, e, v| set(w, e, v, since_credited)) } }
crate::probe::inventory::submit! { crate::watch::Field { path: "probationCredited",
    read: |w, e| read(w, e, credited), set: Some(|w, e, v| set(w, e, v, credited)) } }

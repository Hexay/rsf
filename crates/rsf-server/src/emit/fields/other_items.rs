//! `other` group, area items (DroppedItem, ItemDefinition, ItemManager, BaseProjectile, ServerProjectile, PlayerLoot):
//! hand field entries (research/emit/FIELDS.md). Owner: fields-vehicles.
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::guns::reload::ReloadState;
use crate::probe::{V, inventory};
use crate::vector::Leaf;

/// A gun's reload state; one never reloaded has none yet and reads as the defaults (`guns::reload`).
fn reload(w: &World, e: Entity) -> Option<ReloadState> {
    crate::deployable::ctx::is(w, e, "BaseProjectile").then(|| w.get::<ReloadState>(e).copied().unwrap_or_default())
}

fn set_reload<T: Leaf>(w: &mut World, e: Entity, j: &Value, f: fn(&mut ReloadState, T)) -> Result<(), String> {
    let mut s = reload(w, e).ok_or(crate::vector::fields::UNMODELLED)?;
    f(&mut s, T::from_json(j, w)?);
    w.entity_mut(e).insert(s);
    Ok(())
}

/// field: BaseProjectile.reloadStarted
inventory::submit! {
    crate::watch::Field { path: "reloadStarted", read: |w, e| reload(w, e).map(|s| V::Bool(s.started)), set: Some(|w, e, j| set_reload(w, e, j, |s, x| s.started = x)) }
}

/// field: BaseProjectile.reloadFinished
inventory::submit! {
    crate::watch::Field { path: "reloadFinished", read: |w, e| reload(w, e).map(|s| V::Bool(s.finished)), set: Some(|w, e, j| set_reload(w, e, j, |s, x| s.finished = x)) }
}

/// field: BaseProjectile.fractionalInsertCounter
inventory::submit! {
    crate::watch::Field {
        path: "fractionalInsertCounter",
        read: |w, e| reload(w, e).map(|s| V::Int(i64::from(s.fractional_inserts))),
        set: Some(|w, e, j| set_reload(w, e, j, |s, x| s.fractional_inserts = x)),
    }
}

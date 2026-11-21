//! The vector harness's view of a RespawnableLootFridge: its refresh cycle fields.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::fridge::{Fridge, settings, state, update};
use crate::probe::{V, inventory};

fn read(w: &World, e: Entity, f: fn(&Fridge) -> V) -> Option<V> {
    settings(w, e).map(|_| f(&state(w, e)))
}

fn f32_of(v: &Value) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

inventory::submit! {
    crate::watch::Field {
        path: "refreshesUntilFullSpawn",
        read: |w, e| read(w, e, |f| V::Int(f.refreshes_until_full.into())),
        set: Some(|w, e, v| {
            let n = v.as_i64().ok_or("not an int")? as i32;
            update(w, e, |f| f.refreshes_until_full = n);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "openedSinceFullSpawn",
        read: |w, e| read(w, e, |f| V::Bool(f.opened_since_full)),
        set: Some(|w, e, v| {
            let b = v.as_bool().ok_or("not a bool")?;
            update(w, e, |f| f.opened_since_full = b);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "FirstLooterId",
        read: |w, e| read(w, e, |f| V::Int(f.first_looter as i64)),
        set: Some(|w, e, v| {
            let id = v.as_u64().ok_or("not a userid")?;
            update(w, e, |f| f.first_looter = id);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "minSecondsBetweenRefresh",
        read: |w, e| read(w, e, |f| V::F32(f.min)),
        set: Some(|w, e, v| {
            let x = f32_of(v)?;
            update(w, e, |f| f.min = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "maxSecondsBetweenRefresh",
        read: |w, e| read(w, e, |f| V::F32(f.max)),
        set: Some(|w, e, v| {
            let x = f32_of(v)?;
            update(w, e, |f| f.max = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "isLootCountdownRunning",
        read: |w, e| settings(w, e).map(|_| V::Bool(super::refresh::running(w, e).is_some())),
        set: None,
    }
}

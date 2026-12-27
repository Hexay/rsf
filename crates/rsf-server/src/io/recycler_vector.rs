//! The vector harness's view of a `Recycler`'s unsaved fields.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::blueprints::{Recycling, edit_recycling, last_looter, recycling, set_last_looter};
use crate::deployable::ctx;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::probe::{V, inventory};
use crate::watch::Field;

fn read(w: &World, e: Entity, get: fn(Recycling) -> f32) -> Option<V> {
    ctx::is(w, e, "Recycler").then(|| V::F32(get(recycling(w, e))))
}

fn float(v: &Value) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

inventory::submit! {
    Field {
        path: "lastFetchedEfficiency",
        read: |w, e| read(w, e, |r| r.efficiency),
        set: Some(|w, e, v| {
            let x = float(v)?;
            edit_recycling(w, e, |r| r.efficiency = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "scrapRemainder",
        read: |w, e| read(w, e, |r| r.scrap_remainder),
        set: Some(|w, e, v| {
            let x = float(v)?;
            edit_recycling(w, e, |r| r.scrap_remainder = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "<LastLootedByPlayer>k__BackingField",
        read: |w, e| {
            let looter = || last_looter(w, e).and_then(|p| w.get::<Networkable>(p));
            ctx::is(w, e, "Recycler").then(|| looter().map_or(V::Null, |n| V::Id(n.id.0)))
        },
        set: Some(|w, e, v| {
            let player = match v.as_u64() {
                Some(id) => Some(w.resource::<NetIndex>().0.get(&NetId(id)).copied().ok_or_else(|| format!("no player {id}"))?),
                None if v.is_null() => None,
                None => return Err(format!("not an id: {v}")),
            };
            set_last_looter(w, e, player);
            Ok(())
        }),
    }
}

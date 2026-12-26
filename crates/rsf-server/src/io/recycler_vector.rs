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
            let id = |p| w.get::<Networkable>(p).map_or(0, |n| n.id.0);
            ctx::is(w, e, "Recycler").then(|| V::Id(last_looter(w, e).map_or(0, id)))
        },
        set: Some(|w, e, v| {
            let id = v.as_u64().ok_or_else(|| format!("not an id: {v}"))?;
            let player = w.resource::<NetIndex>().0.get(&NetId(id)).copied();
            if id != 0 && player.is_none() {
                return Err(format!("no player {id}"));
            }
            set_last_looter(w, e, player);
            Ok(())
        }),
    }
}

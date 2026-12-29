//! `WireTool.validatedWire*` ([`PendingWire`]) as vector fields.

use bevy_ecs::prelude::{Entity, World};

use super::wire::PendingWire;
use crate::probe::{V, inventory};
use crate::watch::Field;

fn read(w: &World, e: Entity) -> Option<PendingWire> {
    crate::deployable::ctx::is(w, e, "WireTool").then(|| w.get::<PendingWire>(e).copied().unwrap_or_default())
}

fn edit(w: &mut World, e: Entity, f: impl FnOnce(&mut PendingWire)) -> Result<(), String> {
    let mut p = read(w, e).ok_or("not a WireTool")?;
    f(&mut p);
    w.entity_mut(e).insert(p);
    Ok(())
}

inventory::submit! {
    Field {
        path: "<validatedWireEntity>k__BackingField",
        read: |w, e| read(w, e).map(|p| V::Id(p.entity)),
        set: Some(|w, e, v| {
            let id = v.as_u64().ok_or_else(|| format!("not an id: {v}"))?;
            edit(w, e, |p| p.entity = id)
        }),
    }
}
inventory::submit! {
    Field {
        path: "<validatedWireSlot>k__BackingField",
        read: |w, e| read(w, e).map(|p| V::Int(p.slot.into())),
        set: Some(|w, e, v| {
            let slot = v.as_i64().and_then(|s| i32::try_from(s).ok()).ok_or_else(|| format!("not a slot: {v}"))?;
            edit(w, e, |p| p.slot = slot)
        }),
    }
}
inventory::submit! {
    Field {
        path: "<validatedWireIsInput>k__BackingField",
        read: |w, e| read(w, e).map(|p| V::Bool(p.is_input)),
        set: Some(|w, e, v| {
            let input = v.as_bool().ok_or_else(|| format!("not a bool: {v}"))?;
            edit(w, e, |p| p.is_input = input)
        }),
    }
}

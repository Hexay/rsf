//! The `ai` group's hand field entries: out/emit/fields/ai/ (research/emit/FIELDS.md).
//! Gen2/Gen1 brain state is unreadable from `&World` (`Excl` parts): research/emit/FIELDS.md § Entry.
// the `/// field:` markers are the sheet's claim format (FIELDS.md), not rustdoc
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::events::ch47::Ch47;
use crate::livestock::sync;
use crate::probe::V;
use crate::vector::FromValue;

fn decode<T: FromValue>(v: &Value) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

fn livestock(w: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(w, e, "LivestockAnimal")
}

/// The livestock sync var at weaver id `i` (`sync::ranges`), overwritten in the auto-saved bytes; no
/// send is queued (a vector `pre` restores state, it doesn't network it).
fn write_var(w: &mut World, e: Entity, i: usize, bytes: &[u8]) -> Result<(), String> {
    if !livestock(w, e) {
        return Err(crate::vector::fields::UNMODELLED.into());
    }
    let b = crate::entity::sync_vars::bytes_mut(w, e).ok_or("no sync var bytes")?;
    let r = sync::ranges(b).ok_or("sync var bytes run short")?[i].clone();
    b.get_mut(r.start..r.start + bytes.len()).ok_or("sync var out of range")?.copy_from_slice(bytes);
    Ok(())
}

fn ch47<T>(w: &mut World, e: Entity, f: impl FnOnce(&mut Ch47) -> T) -> Result<T, String> {
    Ok(f(&mut *w.get_mut::<Ch47>(e).ok_or("no Ch47")?))
}

/// field: Rust.Ai.Gen2.LivestockAnimal.__sync_IsMale
inventory::submit! {
    crate::watch::Field {
        path: "__sync_IsMale",
        read: |w, e| livestock(w, e).then(|| V::Bool(sync::of(w, e).is_male)),
        set: Some(|w, e, v| write_var(w, e, 0, &[u8::from(decode::<bool>(v)?)])),
    }
}

/// field: Rust.Ai.Gen2.LivestockAnimal.__sync_LeadingPlayer
inventory::submit! {
    crate::watch::Field {
        path: "__sync_LeadingPlayer",
        read: |w, e| livestock(w, e).then(|| match sync::of(w, e).leading {
            0 => V::Null,
            id => V::Id(id),
        }),
        set: Some(|w, e, v| {
            let id = if v.is_null() { 0 } else { v.as_u64().ok_or_else(|| format!("not a net id: {v}"))? };
            write_var(w, e, usize::from(sync::LEADING_PLAYER), &id.to_le_bytes())
        }),
    }
}

/// field: Rust.Ai.Gen2.LivestockAnimal.__sync_Genes
inventory::submit! {
    crate::watch::Field {
        path: "__sync_Genes",
        read: |w, e| livestock(w, e).then(|| V::Int(i64::from(sync::of(w, e).genes))),
        set: Some(|w, e, v| write_var(w, e, 5, &decode::<i32>(v)?.to_le_bytes())),
    }
}

/// field: CH47HelicopterAIController.landingTarget
inventory::submit! {
    crate::watch::Field {
        path: "landingTarget",
        read: |w, e| w.get::<Ch47>(e).map(|h| V::from(h.landing_target)),
        set: Some(|w, e, v| {
            let p = decode(v)?;
            ch47(w, e, |h| h.landing_target = p)
        }),
    }
}

/// field: BaseAIBrain.mainInterestPoint
inventory::submit! {
    crate::watch::Field {
        path: "mainInterestPoint",
        read: |w, e| w.get::<Ch47>(e).map(|h| V::from(h.brain.mip)),
        set: Some(|w, e, v| {
            let p = decode(v)?;
            ch47(w, e, |h| h.brain.mip = p)
        }),
    }
}

/// field: BaseAIBrain.<Age>k__BackingField
inventory::submit! {
    crate::watch::Field {
        path: "<Age>k__BackingField",
        read: |w, e| w.get::<Ch47>(e).map(|h| V::F32(h.brain.age)),
        set: Some(|w, e, v| {
            let a = decode(v)?;
            ch47(w, e, |h| h.brain.age = a)
        }),
    }
}

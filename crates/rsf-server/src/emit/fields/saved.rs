//! Saved fields: an entity field vanilla's `Save` copies into the message as is reads back from ours'
//! save of the entity, for a path no hand registration reads on it (research/emit/FIELDS.md § Kind).
//! A type with its `Load` in [`LOADERS`] also takes a set: the value goes into ours' save and the
//! type's `Load` reads it back. The table is generated (tools/emit-saved.py from `rsre xref save-map`).

use std::collections::HashMap;
use std::sync::OnceLock;

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf as P;
use serde_json::Value;

use crate::entity::save::SaveInfo;
use crate::probe::V;
use crate::vector::FromValue;

type Get = fn(&P::Entity) -> Option<V>;
type Put = fn(&mut P::Entity, &Value) -> Option<()>;
type Row = (&'static str, Get, Put);
type Load = fn(&mut World, Entity, &P::Entity) -> Option<()>;

include!("../generated/saved_fields.rs");

/// The types whose saved fields take a set, and their `Load`. HarborCraneContainerPickup stays out
/// until its net-id gap is ported: a set there unmasks ReplenishContainers' divergence.
const LOADERS: &[(&str, Load)] = &[("CargoShip", |w, e, s| {
    crate::events::cargo::load(w, e, s.cargo_ship.as_deref()?);
    Some(())
})];

fn rows(field: &str) -> &'static [Row] {
    static MAP: OnceLock<HashMap<&'static str, Vec<Row>>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m: HashMap<&'static str, Vec<Row>> = HashMap::new();
        SAVED.iter().for_each(|&(t, f, get, put)| m.entry(f).or_default().push((t, get, put)));
        m
    });
    map.get(field).map_or(&[], Vec::as_slice)
}

fn row(w: &World, e: Entity, path: &str) -> Option<&'static Row> {
    rows(path).iter().find(|(t, ..)| crate::deployable::ctx::is(w, e, t))
}

/// Ours' disk save of `e`: a superset of the network one (disk-only fields like a cargo ship's lifetime).
fn save_of(w: &World, e: Entity) -> Option<P::Entity> {
    // a field read, not a call: the Save chain's records stay out of the trace
    let _quiet = crate::probe::muted();
    let sim = w.resource::<crate::sim::SimTime>();
    let info = SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: sim.seconds(), frame: sim.frame, for_disk: true };
    crate::entity::save::save(w, e, info)
}

/// `e`'s field at `path` as its save carries it; None when no Save of `e`'s class copies it.
pub fn read(w: &World, e: Entity, path: &str) -> Option<V> {
    let &(_, get, _) = row(w, e, path)?;
    get(&save_of(w, e)?)
}

/// Sets `path` through ours' save and the type's `Load`; None when no [`LOADERS`] type saves it
/// on `e`. An Err names ours' value after the load when it still differs.
pub fn write(w: &mut World, e: Entity, path: &str, val: &Value) -> Option<Result<(), String>> {
    let &(t, get, put) = row(w, e, path)?;
    let &(_, load) = LOADERS.iter().find(|(l, _)| *l == t)?;
    let mut s = save_of(w, e)?;
    if get(&s).is_some_and(|v| &v.json() == val) {
        return Some(Ok(()));
    }
    if put(&mut s, val).is_none() {
        return Some(Err(format!("can't decode {val}")));
    }
    let _quiet = crate::probe::muted();
    load(w, e, &s)?;
    let got = save_of(w, e).as_ref().and_then(get).map_or(Value::Null, |v| v.json());
    Some(if &got == val { Ok(()) } else { Err(format!("not settable (ours {got}, vanilla {val})")) })
}

//! Saved fields: an entity field vanilla's `Save` copies into the message as is reads back from ours'
//! save of the entity, for a path no hand registration reads on it (research/emit/FIELDS.md § Kind).
//! The table is generated (tools/emit-saved.py from `rsre xref save-map`).

use std::collections::HashMap;
use std::sync::OnceLock;

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf as P;

use crate::entity::save::SaveInfo;
use crate::probe::V;

type Get = fn(&P::Entity) -> Option<V>;
type Row = (&'static str, Get);

include!("../generated/saved_fields.rs");

fn rows(field: &str) -> &'static [Row] {
    static MAP: OnceLock<HashMap<&'static str, Vec<Row>>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m: HashMap<&'static str, Vec<Row>> = HashMap::new();
        SAVED.iter().for_each(|&(t, f, get)| m.entry(f).or_default().push((t, get)));
        m
    });
    map.get(field).map_or(&[], Vec::as_slice)
}

/// `e`'s field at `path` as its network save carries it; None when no Save of `e`'s class copies it.
pub fn read(w: &World, e: Entity, path: &str) -> Option<V> {
    let &(_, get) = rows(path).iter().find(|(t, _)| crate::deployable::ctx::is(w, e, t))?;
    // a field read, not a call: the Save chain's records stay out of the trace
    let _quiet = crate::probe::muted();
    let sim = w.resource::<crate::sim::SimTime>();
    let info = SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: sim.seconds(), frame: sim.frame, for_disk: false };
    get(&crate::entity::save::save(w, e, info)?)
}

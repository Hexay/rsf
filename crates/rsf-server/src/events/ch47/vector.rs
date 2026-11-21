//! `AirfieldCallChinookTerminal`'s statics for the vector bench, read off `Ch47Data::airfield`
//! (no terminal is spawned here: a vector holding another value fails to build).

use crate::probe::V;

use super::data::Ch47Data;

inventory::submit! {
    crate::watch::Static {
        path: "AirfieldCallChinookTerminal.isActive",
        read: |w| V::Bool(w.get_resource::<Ch47Data>().is_some_and(|d| d.airfield.active)),
        set: None,
    }
}

inventory::submit! {
    crate::watch::Static {
        path: "AirfieldCallChinookTerminal.selectedChinook",
        read: |w| w.get_resource::<Ch47Data>().and_then(|d| d.airfield.selected).map_or(V::Null, |e| V::ent(w, e)),
        set: None,
    }
}

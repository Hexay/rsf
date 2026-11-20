//! Vector state paths of a `StorageContainer` or `ContainerIOEntity` (`crate::watch::Field`): its
//! prefab constants, read-only.

use bevy_ecs::prelude::*;

use crate::probe::V;
use crate::truth::base_fields::BaseFields;
use crate::watch::Field;

fn read(w: &World, e: Entity, f: fn(&BaseFields, bool) -> Option<V>) -> Option<V> {
    let base = &crate::deployable::ctx::prefab(w, e)?.fields.base;
    f(base, base.require_auth_if_not_locked?)
}

crate::probe::inventory::submit! {
    Field { path: "lootPanelName", read: |w, e| read(w, e, |b, _| b.container_io_panel.clone().map(V::Str)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "requireAuthIfNotLocked", read: |w, e| read(w, e, |_, r| Some(V::Bool(r))), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "onlyOneUser", read: |w, e| read(w, e, |b, _| Some(V::Bool(b.only_one_user))), set: None }
}

crate::probe::inventory::submit! {
    Field {
        path: "needsBuildingPrivilegeToUse",
        read: |w, e| read(w, e, |b, _| Some(V::Bool(b.needs_building_privilege_to_use))),
        set: None,
    }
}

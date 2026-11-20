//! Vector state paths of a `StorageContainer` (`crate::watch::Field`): its prefab constants, read-only.

use bevy_ecs::prelude::*;

use crate::probe::V;
use crate::truth::base_fields::BaseFields;
use crate::watch::Field;

fn read(w: &World, e: Entity, f: fn(&BaseFields, &(String, bool)) -> V) -> Option<V> {
    let base = &crate::deployable::ctx::prefab(w, e)?.fields.base;
    base.storage_loot_panel.as_ref().map(|p| f(base, p))
}

crate::probe::inventory::submit! {
    Field { path: "lootPanelName", read: |w, e| read(w, e, |_, p| V::Str(p.0.clone())), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "requireAuthIfNotLocked", read: |w, e| read(w, e, |_, p| V::Bool(p.1)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "onlyOneUser", read: |w, e| read(w, e, |b, _| V::Bool(b.only_one_user)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "needsBuildingPrivilegeToUse", read: |w, e| read(w, e, |b, _| V::Bool(b.needs_building_privilege_to_use)), set: None }
}

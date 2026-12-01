//! `GameObjectRef`: a serialized prefab reference, held here as its `resourcePath`.

use super::prefabs::{PrefabInfo, Prefabs};

/// `GameObjectRef.GetEntity()`'s answer: the prefab's `BaseEntity` component.
#[derive(Debug, Clone, Copy)]
pub struct PrefabEntity<'a> {
    pub info: &'a PrefabInfo,
    /// Its baked `prefabID` ([`Prefabs::runtime_id`]), what `child.prefabID` compares against.
    pub prefab_id: u32,
}

impl PrefabEntity<'_> {
    /// `Is<T>()` / `is T` on the component.
    pub fn is(&self, type_name: &str) -> bool {
        self.info.is(type_name)
    }
}

impl Prefabs {
    /// port: GameObjectRef.GetEntity — `Get()` (ResourceRef → GameManifest.GUIDToObject: the
    /// asset at the ref's path), then its `BaseEntity`; None for an unknown or entity-less path.
    #[crate::probe::hit]
    pub fn get_entity(&self, path: &str) -> Option<PrefabEntity<'_>> {
        let id = self.id_of(path)?;
        Some(PrefabEntity { info: self.get(id)?, prefab_id: self.runtime_id(id) })
    }
}

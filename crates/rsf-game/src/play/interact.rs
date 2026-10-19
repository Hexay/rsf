//! What E does to a network entity, from the scripts on its prefab's root in the player's
//! install: the RPC vanilla's client sends for that type.

use crate::assets::AssetDb;
use bevy::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// RPC `Pickup` (`CollectibleEntity`, `WorldItem`).
    Pickup,
    /// `RPC_OpenLoot` (`StorageContainer`).
    Loot,
}

impl Use {
    pub fn verb(self) -> &'static str {
        match self {
            Use::Pickup => "pick up",
            Use::Loot => "open",
        }
    }
}

/// Per prefab id, resolved once.
#[derive(Resource, Default)]
pub struct UseKinds(HashMap<u32, Option<Use>>);

impl UseKinds {
    pub fn kind(&mut self, db: &AssetDb, prefab_id: u32) -> Option<Use> {
        *self.0.entry(prefab_id).or_insert_with(|| {
            let path = db.catalog.pool_path(prefab_id)?;
            let scripts = rsf_assets::behaviour::root_scripts(db.res, db.catalog, &path)
                .inspect_err(|e| warn!("{path}: root scripts: {e}"))
                .ok()?;
            classify(&scripts)
        })
    }
}

// Gotcha: the install names only each component's concrete class, never its bases, so every
// subclass is listed. TODO: more StorageContainer subclasses as the server ports them.
fn classify(scripts: &[String]) -> Option<Use> {
    scripts.iter().find_map(|s| match s.as_str() {
        "CollectibleEntity" | "WorldItem" | "DroppedItem" => Some(Use::Pickup),
        "StorageContainer" | "LootContainer" | "BoxStorage" | "DroppedItemContainer" => {
            Some(Use::Loot)
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_root_script() {
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(classify(&s(&["CollectibleEntity"])), Some(Use::Pickup));
        assert_eq!(classify(&s(&["Foo", "DroppedItem"])), Some(Use::Pickup));
        assert_eq!(classify(&s(&["LootContainer"])), Some(Use::Loot));
        assert_eq!(classify(&s(&["ResourceEntity"])), None);
    }
}

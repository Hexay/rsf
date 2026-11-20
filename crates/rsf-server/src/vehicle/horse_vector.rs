//! Vector state paths of a horse loot call (`crate::watch::Field`): the horse's prefab constants,
//! and the looter's `hasOpenedLoot` (ours has no `Radiation.water_loot_damage`, off by default:
//! it stays false).

use crate::probe::V;
use crate::watch::Field;

fn horse(w: &bevy_ecs::world::World, e: bevy_ecs::entity::Entity) -> bool {
    super::loot::is_horse(w, e)
}

crate::probe::inventory::submit! {
    Field { path: "lootPanelName", read: |w, e| horse(w, e).then(|| V::Str(super::loot::LOOT_PANEL.into())), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "storagePanelName", read: |w, e| horse(w, e).then(|| V::Str(super::loot::STORAGE_PANEL.into())), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "needsBuildingPrivilegeToUse", read: |w, e| horse(w, e).then_some(V::Bool(false)), set: None }
}

crate::probe::inventory::submit! {
    Field {
        path: "hasOpenedLoot",
        read: |w, e| w.get::<crate::entity::player::Player>(e).map(|_| V::Bool(false)),
        set: None,
    }
}

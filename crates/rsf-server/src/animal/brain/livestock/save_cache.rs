//! Live mode's `BaseNetworkable` save cache of the live animals (`_SaveCache`): built at boot
//! (`SaveRestore.GetSaveCache`, the loaded record), cleared by every `SendNetworkUpdate`
//! (`InvalidateNetworkCache`), rebuilt at the save's `WarmUpEntityCaches`. Replaces the `herd_pose`
//! pins (vanilla's builds) for them: `livestock::save_pose`.

use std::cell::RefCell;
use std::collections::HashMap;

use bevy_ecs::world::WorldId;

thread_local! {
    // Gotcha: not a resource (see mod.rs SHADOW); NetworkDirty's insert hook writes it, also while
    // the clocks hold SpawnPins' fields taken
    static CLEARED: RefCell<Option<(WorldId, HashMap<u64, bool>)>> = const { RefCell::new(None) };
}

/// The live animals, each cache as built at boot.
pub(super) fn start(world: WorldId, ids: &[u64]) {
    CLEARED.set(Some((world, ids.iter().map(|&id| (id, false)).collect())));
}

/// `InvalidateNetworkCache` on net id `id` (`NetworkDirty`'s insert hook).
pub fn cleared(world: WorldId, id: u64) {
    CLEARED.with_borrow_mut(|c| {
        if let Some((w, m)) = c.as_mut()
            && *w == world
            && let Some(v) = m.get_mut(&id)
        {
            *v = true;
        }
    });
}

/// The live animals and whether their cache was cleared since boot.
pub fn live(world: WorldId) -> Vec<(u64, bool)> {
    CLEARED.with_borrow(|c| match c {
        Some((w, m)) if *w == world => {
            let mut v: Vec<_> = m.iter().map(|(&id, &v)| (id, v)).collect();
            v.sort_unstable();
            v
        }
        _ => Vec::new(),
    })
}

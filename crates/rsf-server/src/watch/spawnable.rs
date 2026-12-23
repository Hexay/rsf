//! `Spawnable.Add`'s pose. Ours keeps the position with a population (`entity::spawn::Spawnable`) and no rotation
//! (only `SpawnIndividual` reads it, outside a save load); a dungeon portal never moves, so its own pose is both.

use bevy_ecs::prelude::{Entity, World};

use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::bounds::transform_rotation;
use crate::entity::spawn::Spawnable;
use crate::probe::{V, inventory};

fn dungeon<T: Into<V>>(w: &World, e: Entity, f: impl FnOnce(&World) -> Option<T>) -> Option<V> {
    ctx::is(w, e, "HalloweenDungeon").then(|| f(w).map_or(V::Null, Into::into))
}

inventory::submit! {
    super::Field {
        path: "_spawnable.SpawnPosition",
        read: |w, e| dungeon(w, e, |w| w.get::<Spawnable>(e).map(|s| s.position).or_else(|| w.get::<Transform>(e).map(|t| t.position))),
        set: None,
    }
}

inventory::submit! {
    super::Field { path: "_spawnable.SpawnRotation", read: |w, e| dungeon(w, e, |w| Some(transform_rotation(w, e))), set: None }
}

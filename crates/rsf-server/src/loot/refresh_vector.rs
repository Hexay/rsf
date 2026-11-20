//! The vector harness's view of a loot container's refresh interval: the prefab's
//! `minSecondsBetweenRefresh`/`maxSecondsBetweenRefresh` (read-only), and the invoker of
//! `get_shouldRefreshContents`.

use bevy_ecs::prelude::{Entity, World};

use crate::probe::{V, inventory};
use crate::truth::loot::LootTable;
use crate::vector::{Cx, FromProbe, Json, Vector};

/// `refresh::refreshes` on `this`'s loot table.
pub fn should_refresh_contents(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let r = super::refresh::table(world, e).as_ref().is_some_and(super::refresh::refreshes);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

fn constant(w: &World, e: Entity, f: fn(&LootTable) -> f32) -> Option<V> {
    super::refresh::table(w, e).map(|t| V::F32(f(&t)))
}

inventory::submit! {
    crate::watch::Field { path: "minSecondsBetweenRefresh", read: |w, e| constant(w, e, |t| t.min_refresh), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "maxSecondsBetweenRefresh", read: |w, e| constant(w, e, |t| t.max_refresh), set: None }
}

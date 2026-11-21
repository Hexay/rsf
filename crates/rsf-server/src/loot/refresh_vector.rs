//! The vector harness's view of a loot container: the prefab's `minSecondsBetweenRefresh` /
//! `maxSecondsBetweenRefresh` (read-only), and the invokers of `get_shouldRefreshContents` and
//! `GenerateScrap`.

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

/// `generate_scrap` into `this`'s inventory; what finds no room drops at the container.
pub fn generate_scrap(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let t = super::refresh::table(world, e).ok_or("no loot table")?;
    let super::LootInventory(mut c) = world.entity_mut(e).take::<super::LootInventory>().ok_or("no inventory")?;
    let rest = super::generate_scrap(world, &t, &mut c);
    world.entity_mut(e).insert(super::LootInventory(c));
    super::drop_overflow(world, e, rest);
    Ok(crate::vector::ret_json(world, None))
}

/// A fridge's are its own (`fridge_vector`).
fn constant(w: &World, e: Entity, f: fn(&LootTable) -> f32) -> Option<V> {
    if super::fridge::settings(w, e).is_some() {
        return None;
    }
    super::refresh::table(w, e).map(|t| V::F32(f(&t)))
}

inventory::submit! {
    crate::watch::Field { path: "minSecondsBetweenRefresh", read: |w, e| constant(w, e, |t| t.min_refresh), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "maxSecondsBetweenRefresh", read: |w, e| constant(w, e, |t| t.max_refresh), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "scrapAmount", read: |w, e| super::refresh::table(w, e).map(|t| V::Int(i64::from(t.scrap_amount))), set: None }
}

//! The detonator's side of its item's menu: `ItemModSetFrequency.itemsOnCooldown`, and the detonator's fields by vanilla's
//! names. The list's entry is on the held detonator: it is the only item with `onlyFrequency`.

use bevy_ecs::prelude::*;

use super::rf::Rf;
use crate::deployable::ctx;
use crate::probe::V;
use crate::vector::Leaf;

/// `itemsOnCooldown` holds the detonator's item, changed under 2 s ago.
pub(crate) fn on_cooldown(world: &World, detonator: Entity) -> bool {
    let changed = world.get::<Rf>(detonator).and_then(|s| s.menu_change);
    changed.is_some_and(|at| ctx::now(world) - at < 2.0)
}

/// `itemsOnCooldown.Add`, whether or not the detonator took the change.
pub(crate) fn start_cooldown(world: &mut World, detonator: Entity) {
    let now = ctx::now(world);
    if let Some(mut s) = world.get_mut::<Rf>(detonator) {
        s.menu_change = Some(now);
    } else {
        world.entity_mut(detonator).insert(Rf { menu_change: Some(now), ..Default::default() });
    }
}

fn read(world: &World, e: Entity) -> Option<Rf> {
    ctx::is(world, e, "Detonator").then(|| world.get::<Rf>(e).copied().unwrap_or_default())
}

macro_rules! fields {
    ($($path:literal => $at:ident),* $(,)?) => {$(
        crate::probe::inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| read(w, e).map(|s| Leaf::to_v(&s.$at, w)) as Option<V>,
                set: Some(|w, e, v| {
                    let mut s = read(w, e).ok_or("not a Detonator")?;
                    s.$at = Leaf::from_json(v, w)?;
                    w.entity_mut(e).insert(s);
                    Ok(())
                }),
            }
        }
    )*};
}

fields! {
    "frequency" => frequency,
    "nextChangeTime" => next_change,
}

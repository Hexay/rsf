//! `BaseCombatEntity.repair.enabled` per entity: the prefab's value until a type turns it off
//! (`MotorRowboat.OnDied`), which marks the entity [`RepairDisabled`].

use bevy_ecs::prelude::*;

use crate::probe::V;

/// `repair.enabled = false` was set at runtime.
#[derive(Component, Debug, Clone, Copy)]
pub struct RepairDisabled;

fn prefab_enabled(world: &World, e: Entity) -> Option<bool> {
    let n = world.get::<crate::entity::Networkable>(e)?;
    Some(world.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.fields.repair.enabled)
}

/// `repair.enabled` now.
pub fn enabled(world: &World, e: Entity) -> bool {
    world.get::<RepairDisabled>(e).is_none() && prefab_enabled(world, e).unwrap_or(false)
}

pub fn disable(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(RepairDisabled);
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "repair.enabled",
        read: |w, e| prefab_enabled(w, e).map(|_| V::Bool(enabled(w, e))),
        set: Some(|w, e, v| {
            let on = <bool as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            match (on, prefab_enabled(w, e)) {
                (false, Some(_)) => disable(w, e),
                (true, Some(true)) => {
                    w.entity_mut(e).remove::<RepairDisabled>();
                }
                _ => return Err(format!("repair.enabled {on}: the prefab's is off")),
            }
            Ok(())
        }),
    }
}

//! OnEntityEnter (docs/server/PLUGINS-HOOKS.md). Slots (dotnet/RsfHost/WorldHooks.cs): the
//! trigger's entity, the entrant as `other`, `flag` = the trigger's type.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::call;

/// The trigger component a hook passes (the host adds it to the owner's GameObject).
#[derive(Clone, Copy, Debug)]
pub enum TriggerKind {
    /// AutoTurret / NPCAutoTurret `targetTrigger`.
    Target = 0,
    /// A vehicle's TriggerHurtNotChild (`SourceEntity` = the vehicle).
    HurtNotChild = 1,
}

/// OnEntityEnter(trigger, entity) — TriggerBase.OnEntityEnter once `ent` is non-null, before
/// `entityContents.Add`. Non-null: it stays out of the contents (and no `OnEntityEnterTrigger`)
/// until it leaves the trigger's colliders.
pub fn entity_enter(world: &mut World, kind: TriggerKind, owner: Entity, ent: Entity) -> bool {
    subscribed(Hook::OnEntityEnter) && call(world, Hook::OnEntityEnter, owner, Some(ent), Args { flag: kind as i32, ..Args::default() })
}

/// A trigger's contents this step: `overlap` (the entities in its colliders) less the refused.
/// New entrants (in neither `contents` nor `refused`) are asked [`entity_enter`] in overlap
/// order; `refused` keeps the refused still inside.
pub fn admit(world: &mut World, kind: TriggerKind, owner: Entity, contents: &[Entity], refused: &mut Vec<Entity>, overlap: Vec<Entity>) -> Vec<Entity> {
    refused.retain(|e| overlap.contains(e));
    if !subscribed(Hook::OnEntityEnter) {
        return overlap.into_iter().filter(|e| !refused.contains(e)).collect();
    }
    let mut out = Vec::with_capacity(overlap.len());
    for e in overlap {
        if refused.contains(&e) {
            continue;
        }
        if !contents.contains(&e) && entity_enter(world, kind, owner, e) {
            refused.push(e);
            continue;
        }
        out.push(e);
    }
    out
}

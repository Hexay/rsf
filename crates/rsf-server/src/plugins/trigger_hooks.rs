//! OnEntityEnter / OnEntityLeave (docs/server/PLUGINS-HOOKS.md). Slots (dotnet/RsfHost/WorldHooks.cs):
//! the trigger's entity, the entrant as `other`, `flag` = the trigger's type.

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
    /// A workbench's TriggerWorkbench.
    Workbench = 2,
    /// A vehicle's / lift's TriggerParent.
    Parent = 3,
    /// A monument's TriggerRadiation (no owner entity: [`world_enter`]).
    Radiation = 4,
    /// A monument's TriggerSafeZone (no owner entity: [`world_enter`]).
    SafeZone = 5,
}

/// OnEntityEnter for a trigger no entity owns, `zone` = its index among its kind's, at `center`
/// (the host keeps one trigger per kind and index). The answer is not kept: those triggers'
/// effects go by position (radiation dose, `InSafeZone`).
pub fn world_enter(world: &mut World, kind: TriggerKind, zone: usize, center: [f32; 3], ent: Entity) {
    if subscribed(Hook::OnEntityEnter) {
        call(world, Hook::OnEntityEnter, ent, None, Args { flag: kind as i32, value: zone as u64, position: center, ..Args::default() });
    }
}

/// OnEntityLeave for a trigger [`world_enter`] reported.
pub fn world_leave(world: &mut World, kind: TriggerKind, zone: usize, center: [f32; 3], ent: Entity) {
    if subscribed(Hook::OnEntityLeave) {
        call(world, Hook::OnEntityLeave, ent, None, Args { flag: kind as i32, value: zone as u64, position: center, ..Args::default() });
    }
}

/// OnEntityEnter(trigger, entity) — TriggerBase.OnEntityEnter once `ent` is non-null, before
/// `entityContents.Add`. Non-null: it stays out of the contents (and no `OnEntityEnterTrigger`)
/// until it leaves the trigger's colliders. Overrides that call the base first (workbench, parent)
/// go on either way.
pub fn entity_enter(world: &mut World, kind: TriggerKind, owner: Entity, ent: Entity) -> bool {
    subscribed(Hook::OnEntityEnter) && call(world, Hook::OnEntityEnter, owner, Some(ent), Args { flag: kind as i32, ..Args::default() })
}

/// OnEntityLeave(trigger, entity) — TriggerBase.OnEntityLeave once it has contents. Non-null
/// keeps `ent` in `entityContents`, which no trigger of ours reads after it left.
pub fn entity_leave(world: &mut World, kind: TriggerKind, owner: Entity, ent: Entity) {
    if subscribed(Hook::OnEntityLeave) {
        call(world, Hook::OnEntityLeave, owner, Some(ent), Args { flag: kind as i32, ..Args::default() });
    }
}

/// The hooks for `ent` moving from the triggers (owners) `before` to `now`: leaves, then enters.
pub fn moved(world: &mut World, kind: TriggerKind, ent: Entity, before: &[Entity], now: &[Entity]) {
    for &t in before.iter().filter(|t| !now.contains(t)) {
        entity_leave(world, kind, t, ent);
    }
    for &t in now.iter().filter(|t| !before.contains(t)) {
        entity_enter(world, kind, t, ent);
    }
}

/// A trigger's contents this step: `overlap` (the entities in its colliders) less the refused.
/// Those of `contents` gone from it leave; new entrants (in neither `contents` nor `refused`) are
/// asked [`entity_enter`] in overlap order; `refused` keeps the refused still inside.
pub fn admit(world: &mut World, kind: TriggerKind, owner: Entity, contents: &[Entity], refused: &mut Vec<Entity>, overlap: Vec<Entity>) -> Vec<Entity> {
    refused.retain(|e| overlap.contains(e));
    for &e in contents.iter().filter(|e| !overlap.contains(e)) {
        entity_leave(world, kind, owner, e);
    }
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

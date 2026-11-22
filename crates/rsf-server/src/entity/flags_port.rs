//! `BaseEntity.flags` predicates and writers (BaseEntity.cs:178-231, 1586-1740). Breadth pass:
//! unwired; `base::flags` stays what systems call.

use bevy_ecs::prelude::*;
use rustc_hash::FxHashMap;

use crate::base::flags::{self, BROKEN, BUSY, DEBUGGING, DISABLED, LOCKED, ON, ON_FIRE, OPEN, PROTECTED, TRANSFERRING};
use crate::building::Placed;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Transform};
use crate::entity::state_port::has_flag;

/// `BaseEntity.FlagsUpdateMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagsUpdateMode {
    Local,
    SendNetworkUpdateFlags,
    SendNetworkUpdate,
    SendNetworkUpdateImmediate,
}

/// port: BaseEntity.HasAnyFlag — a signed compare: a mask holding `Reserved19` alone is never "any".
#[crate::probe::hit]
pub fn has_any_flag(world: &World, e: Entity, f: i32) -> bool {
    flags::get(world, e) & f > 0
}

/// port: BaseEntity.ParentHasFlag
#[crate::probe::hit]
pub fn parent_has_flag(world: &World, e: Entity, f: i32) -> bool {
    super::hierarchy_port::get_parent_entity(world, e).is_some_and(|p| has_flag(world,p, f))
}

/// port: BaseEntity.IsOn
#[crate::probe::hit]
pub fn is_on(world: &World, e: Entity) -> bool {
    has_flag(world,e, ON)
}

/// port: BaseEntity.IsOpen
#[crate::probe::hit]
pub fn is_open(world: &World, e: Entity) -> bool {
    has_flag(world,e, OPEN)
}

/// port: BaseEntity.IsOnFire
#[crate::probe::hit]
pub fn is_on_fire(world: &World, e: Entity) -> bool {
    has_flag(world,e, ON_FIRE)
}

/// port: BaseEntity.IsLocked
#[crate::probe::hit]
pub fn is_locked(world: &World, e: Entity) -> bool {
    has_flag(world,e, LOCKED)
}

/// port: BaseEntity.IsDebugging
#[crate::probe::hit]
pub fn is_debugging(world: &World, e: Entity) -> bool {
    has_flag(world,e, DEBUGGING)
}

/// port: BaseEntity.IsDisabled — its own flag, else its parent's.
#[crate::probe::hit]
pub fn is_disabled(world: &World, e: Entity) -> bool {
    has_flag(world,e, DISABLED) || parent_has_flag(world, e, DISABLED)
}

/// port: BaseEntity.IsBroken
#[crate::probe::hit]
pub fn is_broken(world: &World, e: Entity) -> bool {
    has_flag(world,e, BROKEN)
}

/// port: BaseEntity.IsBusy
#[crate::probe::hit]
pub fn is_busy(world: &World, e: Entity) -> bool {
    has_flag(world,e, BUSY)
}

/// port: BaseEntity.IsTransferProtected
#[crate::probe::hit]
pub fn is_transfer_protected(world: &World, e: Entity) -> bool {
    has_flag(world,e, PROTECTED)
}

/// port: BaseEntity.IsTransferring
#[crate::probe::hit]
pub fn is_transferring(world: &World, e: Entity) -> bool {
    has_flag(world,e, TRANSFERRING)
}

/// `NpcFireManager.fireGrid`: entities on fire by their x/z when added.
#[derive(Resource, Debug, Default)]
pub struct NpcFireManager(pub FxHashMap<Entity, (f32, f32)>);

/// port: NpcFireManager.Add — TODO(exact): the grid's cell layout (`GetFiresAround`); no server
/// host owns the manager yet (rsf-ai `hazards::FireManager`), so without one this records nothing
/// (a resource made mid-run would shift entity ids: `entity::net_cached`'s gotcha).
#[crate::probe::hit]
pub fn npc_fire_add(world: &mut World, e: Entity) {
    let p = world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
    if let Some(mut m) = world.get_resource_mut::<NpcFireManager>() {
        m.0.insert(e, (p.x, p.z));
    }
}

/// port: NpcFireManager.Remove
#[crate::probe::hit]
pub fn npc_fire_remove(world: &mut World, e: Entity) {
    if let Some(mut m) = world.get_resource_mut::<NpcFireManager>() {
        m.0.remove(&e);
    }
}

/// port: BaseEntity.OnFlagsChanged — BaseEntity's own body; the subclass overrides are
/// `base::on_flags_changed`. TODO(exact): `OnDebugStart` (client debug only).
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, next: i32) {
    if next & ON_FIRE == ON_FIRE && old & ON_FIRE != ON_FIRE {
        npc_fire_add(world, e);
    } else if next & ON_FIRE != ON_FIRE && old & ON_FIRE == ON_FIRE {
        npc_fire_remove(world, e);
    }
}

/// `flags = value` with no callbacks, where the entity keeps them (`base::flags::get`'s order).
/// TODO(exact): an entity with none of those parts keeps no flags (no insert: an archetype move).
pub(crate) fn write_raw(world: &mut World, e: Entity, value: i32) {
    if let Some(mut p) = world.get_mut::<Placed>(e) {
        p.flags = value;
    } else if let Some(mut f) = world.get_mut::<flags::BaseFlags>(e) {
        f.0 = value;
    }
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(b) = r.0.base_entity.as_mut()
    {
        b.flags = value;
    }
    crate::io::mirror_flags(world, e, value);
}

/// port: BaseEntity.SetFlagLocal — then `InvalidateNetworkCache`; `recursive` repeats it on
/// every child.
#[crate::probe::hit]
pub fn set_flag_local(world: &mut World, e: Entity, f: i32, b: bool, recursive: bool) {
    let old = flags::get(world, e);
    let has = old & f == f;
    if b == has {
        return;
    }
    let new = if b { old | f } else { old & !f };
    write_raw(world, e, new);
    on_flags_changed(world, e, old, new);
    crate::base::on_flags_changed(world, e, old, new);
    crate::entity::net_cache::invalidate(world, e);
    if recursive {
        for c in crate::children::children_of(world, e) {
            set_flag_local(world, c, f, b, true);
        }
    }
}

/// `BaseEntity.FlagsUpdateScope`: flag writes whose `OnFlagsChanged` and update run once, at
/// [`FlagsUpdateScope::dispose`].
#[derive(Debug, Clone, Copy)]
pub struct FlagsUpdateScope {
    pub owner: Entity,
    pub old_flags: i32,
    pub mode: FlagsUpdateMode,
}

/// port: BaseEntity.StartSetFlags
#[crate::probe::hit]
pub fn start_set_flags(world: &World, e: Entity, mode: FlagsUpdateMode) -> FlagsUpdateScope {
    FlagsUpdateScope { owner: e, old_flags: flags::get(world, e), mode }
}

impl FlagsUpdateScope {
    /// port: BaseEntity.FlagsUpdateScope.Set — a recursive set opens (and closes) one scope per child.
    #[crate::probe::hit]
    pub fn set(&self, world: &mut World, f: i32, b: bool, recursive: bool) {
        let cur = flags::get(world, self.owner);
        let has = cur & f == f;
        if b == has {
            return;
        }
        write_raw(world, self.owner, if b { cur | f } else { cur & !f });
        if !recursive {
            return;
        }
        for c in crate::children::children_of(world, self.owner) {
            let scope = start_set_flags(world, c, self.mode);
            scope.set(world, f, b, true);
            scope.dispose(world);
        }
    }

    /// `IDisposable.Dispose`: a change runs `OnFlagsChanged`, then the scope's update mode.
    pub fn dispose(self, world: &mut World) {
        let now = flags::get(world, self.owner);
        if self.old_flags != now {
            on_flags_changed(world, self.owner, self.old_flags, now);
            crate::base::on_flags_changed(world, self.owner, self.old_flags, now);
            handle_flags_update_mode(world, self.owner, self.mode);
        }
    }
}

/// port: BaseEntity.HandleFlagsUpdateMode — TODO(exact): `GlobalNetworkHandler.TrySendNetworkUpdate`.
#[crate::probe::hit]
pub fn handle_flags_update_mode(world: &mut World, e: Entity, mode: FlagsUpdateMode) {
    match mode {
        FlagsUpdateMode::Local => crate::entity::net_cache::invalidate(world, e),
        FlagsUpdateMode::SendNetworkUpdateFlags => {
            crate::entity::net_cache::invalidate(world, e);
            let f = flags::get(world, e);
            crate::guns::broadcast::send_flags(world, e, f);
        }
        FlagsUpdateMode::SendNetworkUpdate => {
            world.entity_mut(e).insert(NetworkDirty);
        }
        FlagsUpdateMode::SendNetworkUpdateImmediate => {
            crate::entity::network::send_network_update_immediate(world, e);
        }
    }
}

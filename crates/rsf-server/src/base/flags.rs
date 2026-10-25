//! `BaseEntity.flags` of base-life entities: a placed construction keeps them in `Placed`, a
//! lock (no construction) in [`BaseFlags`], a save-restored entity in its `Restored` form.

use bevy_ecs::prelude::*;

use crate::building::Placed;
use crate::entity::NetworkDirty;
use crate::entity::saved::Restored;

/// `BaseEntity.Flags`.
pub const ON: i32 = 0x2;
pub const OPEN: i32 = 0x8;
pub const LOCKED: i32 = 0x10;
pub const RESERVED1: i32 = 0x80;
pub const RESERVED3: i32 = 0x200;
pub const BUSY: i32 = 0x2000;
pub const RESERVED8: i32 = 0x10000;
pub const RESERVED10: i32 = 0x40000;
pub const RESERVED11: i32 = 0x80000;
pub const RESERVED14: i32 = 0x400_0000;

/// The flags of an entity that is not a placed construction (locks).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BaseFlags(pub i32);

pub fn get(world: &World, e: Entity) -> i32 {
    if let Some(p) = world.get::<Placed>(e) {
        return p.flags;
    }
    if let Some(f) = world.get::<BaseFlags>(e) {
        return f.0;
    }
    world
        .get::<Restored>(e)
        .and_then(|r| r.0.base_entity.as_deref())
        .map_or(0, |b| b.flags)
}

pub fn has(world: &World, e: Entity, flag: i32) -> bool {
    get(world, e) & flag != 0
}

/// port: BaseEntity.SetFlag(flag, b, recursive, networkupdate: false) — `true` when it changed;
/// a change runs `OnFlagsChanged` (`super::on_flags_changed`).
pub fn set_local(world: &mut World, e: Entity, flag: i32, on: bool) -> bool {
    let old = get(world, e);
    let new = if on { old | flag } else { old & !flag };
    if new == old {
        return false;
    }
    if let Some(mut p) = world.get_mut::<Placed>(e) {
        p.flags = new;
    } else if let Some(mut f) = world.get_mut::<BaseFlags>(e) {
        f.0 = new;
    }
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(b) = r.0.base_entity.as_mut()
    {
        b.flags = new;
    }
    super::on_flags_changed(world, e, old, new);
    true
}

/// `SetFlag` with `FlagsUpdateMode.SendNetworkUpdate`: a change is sent with the next updates.
pub fn set(world: &mut World, e: Entity, flag: i32, on: bool) {
    if set_local(world, e, flag, on) {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

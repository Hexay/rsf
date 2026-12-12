//! `BaseEntity.flags` of base-life entities: a placed construction keeps them in `Placed`, a
//! lock (no construction) in [`BaseFlags`], a save-restored entity in its `Restored` form.

use bevy_ecs::prelude::*;

use crate::building::Placed;
use crate::entity::NetworkDirty;
use crate::entity::saved::Restored;

/// `BaseEntity.Flags` (all of it: modules import these rather than re-declaring bits).
pub const PLACEHOLDER: i32 = 0x1;
pub const ON: i32 = 0x2;
pub const ON_FIRE: i32 = 0x4;
pub const OPEN: i32 = 0x8;
pub const LOCKED: i32 = 0x10;
pub const DEBUGGING: i32 = 0x20;
pub const DISABLED: i32 = 0x40;
pub const RESERVED1: i32 = 0x80;
pub const RESERVED2: i32 = 0x100;
pub const RESERVED3: i32 = 0x200;
pub const RESERVED4: i32 = 0x400;
pub const RESERVED5: i32 = 0x800;
pub const BROKEN: i32 = 0x1000;
pub const BUSY: i32 = 0x2000;
pub const RESERVED6: i32 = 0x4000;
pub const RESERVED7: i32 = 0x8000;
pub const RESERVED8: i32 = 0x10000;
pub const RESERVED9: i32 = 0x20000;
pub const RESERVED10: i32 = 0x40000;
pub const RESERVED11: i32 = 0x80000;
pub const IN_USE: i32 = 0x100000;
pub const RESERVED12: i32 = 0x200000;
pub const RESERVED13: i32 = 0x400000;
pub const UNUSED23: i32 = 0x800000;
pub const PROTECTED: i32 = 0x1000000;
pub const TRANSFERRING: i32 = 0x2000000;
pub const RESERVED14: i32 = 0x4000000;
pub const RESERVED15: i32 = 0x8000000;
pub const RESERVED16: i32 = 0x10000000;
pub const RESERVED17: i32 = 0x20000000;
pub const RESERVED18: i32 = 0x40000000;
pub const RESERVED19: i32 = i32::MIN;

/// The flags of an entity that is not a placed construction (locks).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BaseFlags(pub i32);

/// What [`get`] reads, as query data: scans over many entities look them up through a kept
/// `QueryState` (`entity::net_cached::with_query`) instead of one `world.get` per component.
pub type Parts = (Option<&'static Placed>, Option<&'static BaseFlags>, Option<&'static Restored>);

/// [`get`] from its [`Parts`].
pub fn of((placed, base, restored): (Option<&Placed>, Option<&BaseFlags>, Option<&Restored>)) -> i32 {
    match (placed, base) {
        (Some(p), _) => p.flags,
        (None, Some(f)) => f.0,
        (None, None) => restored.and_then(|r| r.0.base_entity.as_deref()).map_or(0, |b| b.flags),
    }
}

/// A `BaseEntity.Flags` value as truth dumps it: its enum name, or a number ("0").
pub fn named(name: &str) -> Option<i32> {
    const NAMES: [&str; 31] = [
        "Placeholder", "On", "OnFire", "Open", "Locked", "Debugging", "Disabled", "Reserved1", "Reserved2", "Reserved3",
        "Reserved4", "Reserved5", "Broken", "Busy", "Reserved6", "Reserved7", "Reserved8", "Reserved9", "Reserved10",
        "Reserved11", "InUse", "Reserved12", "Reserved13", "Unused23", "Protected", "Transferring", "Reserved14",
        "Reserved15", "Reserved16", "Reserved17", "Reserved18",
    ];
    NAMES.iter().position(|n| *n == name).map(|i| 1 << i).or_else(|| name.parse().ok())
}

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
#[crate::probe::hit]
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
    crate::io::mirror_flags(world, e, new);
    super::on_flags_changed(world, e, old, new);
    true
}

/// An entity with no flags store of its own (`Placed`, [`BaseFlags`]) gets a [`BaseFlags`] holding
/// its current flags, so [`set_local`] has somewhere to write.
pub fn ensure_store(world: &mut World, e: Entity) {
    if world.get::<Placed>(e).is_none() && world.get::<BaseFlags>(e).is_none() {
        let now = get(world, e);
        world.entity_mut(e).insert(BaseFlags(now));
    }
}

/// `SetFlag` with `FlagsUpdateMode.SendNetworkUpdate`: a change is sent with the next updates.
pub fn set(world: &mut World, e: Entity, flag: i32, on: bool) {
    if set_local(world, e, flag, on) {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

//! `RustLog` channels and `BaseMonoBehaviour.LogEntry`, an entity's debug log, written to `tracing`.

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::truth::Prefabs;

/// `RustLog.EntryType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryType {
    General,
    Network,
    Hierarchy,
    Serialization,
    Combat,
    Item,
    Audio,
}

/// `RustLog.Levels`: every channel stays 0 (the `log.level` command is not ported).
const LEVELS: [i32; 7] = [0; 7];

/// port: RustLog.GetLevel
#[crate::probe::hit]
pub fn get_level(log: EntryType) -> i32 {
    LEVELS[log as usize]
}

/// `IsDebugging()` as the entity's class answers it: BaseEntity's flag, TravellingVendor's false.
fn is_debugging(world: &World, e: Entity) -> bool {
    super::flags_port::is_debugging(world, e)
        && !world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("TravellingVendor"))
}

/// port: BaseMonoBehaviour.LogEntry(EntryType,int,string) — and the `<T1..T3>` overloads: `msg` is
/// the formatted `fmtString`, built only when it logs.
#[crate::probe::hit]
pub fn log_entry(world: &World, e: Entity, log: EntryType, level: i32, msg: &dyn Fn() -> String) {
    if is_debugging(world, e) || get_level(log) >= level {
        log_impl(world, e, log, level, &msg());
    }
}

/// BaseMonoBehaviour.LogImpl → RustLog.Log: the channel's level is checked again, so a debugging
/// entity under a low level still writes nothing.
fn log_impl(world: &World, e: Entity, log: EntryType, level: i32, msg: &str) {
    if get_level(log) >= level {
        let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
        tracing::info!(target: "rsf_server::rust_log", "[{log:?}] <color=cyan>{id}</color>: {msg}");
    }
}

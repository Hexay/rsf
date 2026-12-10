//! The uids SaveRestore.Load's Spawn loop takes for items that the record's `Load` then drops.
//! Ours registers every saved uid up front, so the takes are replayed against vanilla's running
//! lastUID afterwards: all at once ([`apply`]), or per record inside `lifecycle::init_restored`'s
//! loop on an inline boot (`children::restored::inline_boot`), among the children's takes.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rustc_hash::FxHashMap;

use crate::entity::{NetId, NetIds};
use crate::truth::PrefabInfo;

/// Per loaded record, in file order: its uid, the uids its `Spawn` takes, then the highest item
/// uid its `Load` registers.
#[derive(Resource, Debug, Default)]
pub struct SpawnTakes(Vec<(u64, u32, u64)>);

/// Adds one record (after its uid registered, as `saved::load` walks the file).
pub fn note(world: &mut World, rec: &ProtoEntity, info: &PrefabInfo) {
    let mut items = NetIds::default();
    crate::persist::load::register_uids(&mut items, rec);
    let item_max = items.last();
    let takes = u32::from(catcher_spawn_creates_item(world, info));
    let uid = rec.base_networkable.as_ref().map_or(0, |n| n.uid.0);
    world.get_resource_or_init::<SpawnTakes>().0.push((uid, takes, item_max));
}

/// WaterCatcher.ServerInit's AddResource(1) at a disk load's `Spawn` (see `rsf_io::catcher::
/// server_init`) — before `Load`: no Reserved3 (prefab flags), `currentOilRigMultiplier` 0,
/// outputs unwired, so a new item in its own empty slot.
fn catcher_spawn_creates_item(world: &World, info: &PrefabInfo) -> bool {
    if !info.is("WaterCatcher") {
        return false;
    }
    let flag = |k: &str| info.io.as_ref().and_then(|f| f.get(k)).and_then(|v| v.as_bool()).unwrap_or(false);
    let force = world.get_resource::<crate::io::IoState>().is_some_and(|s| s.io.world.force_enable_conditional_spawning);
    (force || !flag("conditionalSpawning")) && !flag("requireOilSwitchActive")
}

fn register_past(world: &mut World, last: u64) {
    let mut ids = world.resource_mut::<NetIds>();
    if last > ids.last() {
        ids.register(NetId(last));
    }
}

/// The Spawn loop over the records once the map entities took theirs (`after`: vanilla's lastUID
/// then): each record's takes, then its items' `RegisterUID`. Ours' next uid follows the result.
pub fn apply(world: &mut World, after: u64) {
    let Some(SpawnTakes(recs)) = world.remove_resource::<SpawnTakes>() else { return };
    let mut last = after;
    for (_, takes, item_max) in recs {
        last = (last + u64::from(takes)).max(item_max);
    }
    register_past(world, last);
}

/// An inline boot's [`apply`]: ours' next uid follows the map entities'; the records' takes wait
/// for their turn in the loop ([`Loop`]).
pub fn defer(world: &mut World, after: u64) {
    register_past(world, after);
}

/// The records' takes for `lifecycle::init_restored`'s loop, by uid, with each one's file index.
pub struct Loop(FxHashMap<u64, (u32, u64, usize)>);

impl Loop {
    pub fn open(world: &mut World) -> Self {
        let recs = world.remove_resource::<SpawnTakes>().map(|t| t.0).unwrap_or_default();
        Self(recs.into_iter().enumerate().map(|(i, (uid, takes, max))| (uid, (takes, max, i))).collect())
    }

    /// SaveRestore.Load's order: the map entities (`SpawnMapEntities`, by id), then the records in
    /// file order (its `dictionary`'s insertion order, not the uids').
    pub fn sort(&self, es: &mut [(u64, Entity)]) {
        es.sort_unstable_by_key(|&(id, _)| self.0.get(&id).map_or((false, id), |t| (true, t.2 as u64)));
    }

    /// The uids `uid`'s `Spawn` takes (`ServerInit`) for items its `Load` drops.
    pub fn spawn(&self, world: &mut World, uid: u64) {
        for _ in 0..self.0.get(&uid).map_or(0, |t| t.0) {
            world.resource_mut::<NetIds>().take();
        }
    }

    /// `uid`'s `Load`: its items' `RegisterUID`.
    pub fn load(&self, world: &mut World, uid: u64) {
        if let Some(&(_, max, _)) = self.0.get(&uid) {
            register_past(world, max);
        }
    }
}

//! The uids SaveRestore.Load's Spawn loop takes for items that the record's `Load` then drops.
//! Ours registers every saved uid up front, so the takes are replayed against vanilla's running
//! lastUID afterwards ([`apply`]).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::{NetId, NetIds};
use crate::truth::PrefabInfo;

/// Per loaded record, in file order: uids its `Spawn` takes, then the highest item uid its
/// `Load` registers.
#[derive(Resource, Debug, Default)]
pub struct SpawnTakes(Vec<(u32, u64)>);

/// Adds one record (after its uid registered, as `saved::load` walks the file).
pub fn note(world: &mut World, rec: &ProtoEntity, info: &PrefabInfo) {
    let mut items = NetIds::default();
    crate::persist::load::register_uids(&mut items, rec);
    let item_max = items.last();
    let takes = u32::from(catcher_spawn_creates_item(world, info));
    world.get_resource_or_init::<SpawnTakes>().0.push((takes, item_max));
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

/// The Spawn loop over the records once the map entities took theirs (`after`: vanilla's lastUID
/// then): each record's takes, then its items' `RegisterUID`. Ours' next uid follows the result.
pub fn apply(world: &mut World, after: u64) {
    let Some(SpawnTakes(recs)) = world.remove_resource::<SpawnTakes>() else { return };
    let mut last = after;
    for (takes, item_max) in recs {
        last = (last + u64::from(takes)).max(item_max);
    }
    let mut ids = world.resource_mut::<NetIds>();
    if last > ids.last() {
        ids.register(NetId(last));
    }
}

//! The pose a livestock animal's disk record carries (replays only: `rsf.pins` `clock_ticks`
//! `herd_pose`, tools/tap HerdTap). Vanilla writes each entity's save cache
//! (`BaseNetworkable.GetSaveCache`), rebuilt at a save only when a `SendNetworkUpdate` cleared it
//! since: an animal walking on the navmesh saves where it stood at that save's cache warm-up
//! (≥ 1 frame after the window's `save-end` marker), one never cleared keeps its loaded pose.
//! HerdTap records each cache build's pose; ours' end save takes the builds after its marker
//! ([`pin_save_poses`]). Captures without those records save the transform. Live animals
//! (`rsf.livestock.live`) model the cache instead (`animal::brain::livestock_save_cache`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::clocks::pins::{ClockPins, Tick};
use crate::entity::saved::Restored;
use crate::entity::{NetIndex, Networkable};
use crate::gather::pins::SpawnPins;
use crate::truth::Prefabs;

/// Pinned: vanilla built the animal's save cache with this pose.
pub fn cache(c: &mut ClockPins, id: u64, tick: &Tick) {
    if let (Some(pos), Some(rot)) = (tick.pos, tick.rot) {
        c.cached_poses.insert(id, (pos, rot));
    }
}

fn bits(v: &rsf_proto::generated::unityengine::Vector3) -> [u32; 3] {
    [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

/// port: SaveRestore.WarmUpEntityCaches, as pinned, before ours' end save: the builds recorded
/// after the marker, then (in a capture with the records) the loaded pose of each animal whose
/// cache no build replaced.
#[crate::probe::hit]
pub fn pin_save_poses(world: &mut World) {
    let Some(mut c) = world.get_resource_mut::<SpawnPins>().map(|mut p| std::mem::take(&mut p.clocks)) else { return };
    for (k, q) in std::mem::take(&mut c.herd_pose) {
        if let (Ok(id), Some(t)) = (k.parse::<u64>(), q.back()) {
            cache(&mut c, id, t);
            super::familiarity::cache(world, id);
        }
    }
    // Live: a cache cleared since boot builds now from the current state (no pose entry: the
    // transform), one never cleared is the loaded record's.
    let live = crate::animal::brain::livestock_save_cache::live(world.id());
    let mut rebuilt = Vec::new();
    for &(id, cleared) in &live {
        tracing::debug!(target: "rsf_server::validate", "livestock {id}: save cache cleared since boot {cleared}");
        if cleared {
            c.cached_poses.remove(&id);
            super::familiarity::cache(world, id);
            rebuilt.push(id);
        }
    }
    if !c.cached_poses.is_empty() || live.len() > rebuilt.len() {
        let prefabs = world.resource::<Prefabs>();
        for (id, &e) in &world.resource::<NetIndex>().0 {
            let livestock = world.get::<Networkable>(e).and_then(|n| prefabs.get(n.prefab_id)).is_some_and(|p| p.fields.livestock.is_some());
            let loaded = world.get::<Restored>(e).and_then(|r| r.0.base_entity.as_deref());
            if let (true, Some(b), false) = (livestock, loaded, rebuilt.contains(&id.0)) {
                c.cached_poses.entry(id.0).or_insert((bits(&b.pos), bits(&b.rot)));
            }
        }
    }
    world.resource_mut::<SpawnPins>().clocks = c;
}

/// The disk record's pose (`persist::disk::finish`).
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0).filter(|&id| crate::entity::id_pins::vanilla_rows(world, id)) else { return };
    let Some(&(pos, rot)) = world.get_resource::<SpawnPins>().and_then(|p| p.clocks.cached_poses.get(&id)) else { return };
    if let Some(b) = msg.base_entity.as_deref_mut() {
        b.pos = super::herd::vec3(pos).proto();
        b.rot = super::herd::vec3(rot).proto();
    }
}

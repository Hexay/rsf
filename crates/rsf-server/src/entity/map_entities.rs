//! The map's own entities a save load keeps (truth `mapentities.<size>.<seed>.json`: sirens,
//! alarms, oil rig radiation spheres): `SaveRestore.Load` spawns them after the save's records registered their
//! uids and before the records spawn, so they take the ids right after the highest record uid,
//! in `FindMapEntities` order (tools/tap SpawnOrder sorts it by the dump's `key`).

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::NetId;
use super::map_spawn::Rec;
use crate::math::Vec3;

/// Vanilla's lastUID after the records registered (`InitLoad` → `RegisterUID`, and the modular
/// vehicles' `PreServerLoad` chassis takes): where the map entities' ids start.
#[derive(Resource, Debug, Clone, Copy)]
pub struct MapEntityBase(pub u64);

/// The dump: one world's map entities.
#[derive(Deserialize)]
struct Dump {
    seed: u32,
    size: u32,
    entities: Vec<Rec>,
}

/// port: SaveRestore.ClearMapEntities — the map entities it leaves: the world's own dump where there is one, else
/// worked out from the map.
#[crate::probe::hit]
fn kept(world: &World) -> Option<Vec<Rec>> {
    let Some(path) = crate::truth::per_world::require(world, "mapentities") else {
        return Some(super::map_prefabs::find(world)?.into_iter().filter(|r| r.kept).collect());
    };
    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Dump>(&t).map_err(|e| e.to_string()));
    let dump = read.map_err(|e| tracing::warn!("map entities off: {}: {e}", path.display())).ok()?;
    let w = world.resource::<crate::world::WorldInfo>();
    if (dump.seed, dump.size) != (w.seed, w.size) {
        tracing::warn!("map entities off: data is for world {}/{}, this is {}/{}", dump.seed, dump.size, w.seed, w.size);
        return None;
    }
    Some(dump.entities)
}

/// port: SaveRestore.SpawnMapEntities — each kept map entity `SpawnAsMapEntity`'d, ids from
/// [`MapEntityBase`] on. Their ServerInit runs with the records' (`lifecycle::init_restored`).
/// `boot_only` (a running server's save, `SpawnPins::live_save`): vanilla made them at its own
/// boot, so they take ids aside (`NetIds::aside`) and window-made ids stay vanilla's.
/// Returns vanilla's lastUID after them (0 without a save).
#[crate::probe::hit]
pub fn spawn(world: &mut World, boot_only: bool) -> u64 {
    let Some(MapEntityBase(base)) = world.get_resource::<MapEntityBase>().copied() else { return 0 };
    let Some(recs) = kept(world) else { return base };
    // still the scene's GameObjects (ClearMapEntities keeps them): their scene names stay
    let go_paths = super::map_spawn::go_paths(world);
    let place = |world: &mut World| {
        let mut placed = 0;
        for (k, r) in recs.iter().enumerate() {
            let id = (!boot_only).then(|| NetId(base + 1 + k as u64));
            if let Some(id) = id {
                // vanilla takes these (TakeUID), ours registers them after the records' item uids
                crate::determinism::spawnlog::took(id.0, std::panic::Location::caller());
            }
            let rot = crate::math::unity::euler_angles(rsf_physics::quat(r.rot[0], r.rot[1], r.rot[2], r.rot[3]));
            let pos = Vec3::new(r.pos[0], r.pos[1], r.pos[2]);
            // kept map entities are the `DisableSave` ones (ClearMapEntities): never in the save list
            let unsaved = crate::persist::save_list::Unsaved;
            let scene = super::map_spawn::SceneFields { go_path: go_paths.get(&r.key).cloned(), ..Default::default() };
            if super::spawn::create_prefab_with(world, id, r.prefab_id, pos, rot.into(), Vec3::new(1.0, 1.0, 1.0), (unsaved, scene)).is_some() {
                placed += 1;
            }
        }
        placed
    };
    let placed = if boot_only { super::NetIds::aside(world, place) } else { place(world) };
    tracing::info!("map entities: {placed}/{} from {}", recs.len(), base + 1);
    if boot_only { base } else { base + recs.len() as u64 }
}

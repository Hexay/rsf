//! A fresh world's map entities (truth `mapspawn.<size>.<seed>.json`, else `map_prefabs`): every entity the map's
//! monuments carry, spawned when no save loaded, in tools/tap SpawnOrder's `key` order. The
//! scene-authored IO wires come with the dump (far ends by map key). PostMapEntitySpawn overrides:
//! `map_post`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::Networkable;
use crate::math::Vec3;

/// A fresh world's map entity: its scene-serialized fields apply at ServerInit.
#[derive(Component, Debug)]
pub struct SceneSpawned;

/// A map entity's scene-authored instance fields (truth mapspawn.json; `None` = the prefab's).
/// Spawned with the entity, so its ServerInit sees them.
#[derive(Component, Debug, Default)]
pub struct SceneFields {
    /// GameObject hierarchy path (`goPath`): a monument object keeps its scene name, e.g.
    /// `/Shopkeeper_VM_Invis (4)` (tools/tap InvokeOrder.Where's site).
    pub go_path: Option<String>,
    /// NPCVendingMachine `vendingOrders` asset name.
    pub vending_orders: Option<String>,
    /// NPCVendingMachine `Phrase.token`: a monument's shops have names their prefab lacks.
    pub translation_token: Option<String>,
    /// An IOEntity's `{inputs, outputs}` slot arrays when the scene's lengths differ from the
    /// prefab's (`ioSlots`, entities.json's slot form).
    pub io_slots: Option<serde_json::Value>,
}

/// `fields` (a prefab's IO fields) with a map entity's scene slot arrays in place of the prefab's.
pub fn scene_io_fields(world: &World, e: Entity, fields: IoFields) -> IoFields {
    let Some(s) = world.get::<SceneFields>(e).and_then(|f| f.io_slots.as_ref()) else { return fields };
    let mut m = (*fields).clone();
    for k in ["inputs", "outputs"] {
        if let Some(v) = s.get(k) {
            m.insert(k.into(), v.clone());
        }
    }
    std::sync::Arc::new(m)
}

type IoFields = std::sync::Arc<serde_json::Map<String, serde_json::Value>>;

#[derive(Deserialize)]
struct Dump {
    seed: u32,
    size: u32,
    entities: Vec<Rec>,
}

/// One entity the map carries, before its spawn.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Rec {
    pub key: String,
    #[serde(rename = "prefabID")]
    pub prefab_id: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: Option<[f32; 3]>,
    #[serde(default)]
    pub kept: bool,
    pub skip: Option<String>,
    #[serde(default, rename = "ioOutputs")]
    pub io_outputs: Vec<Wire>,
    /// Vanilla's flags after the spawn: the scene's per-instance fields show only here.
    #[serde(default)]
    pub flags: i32,
    #[serde(rename = "goPath")]
    pub go_path: Option<String>,
    #[serde(rename = "vendingOrders")]
    pub vending_orders: Option<String>,
    #[serde(rename = "translationToken")]
    pub translation_token: Option<String>,
    #[serde(rename = "ioSlots")]
    pub io_slots: Option<serde_json::Value>,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Wire {
    pub slot: usize,
    pub to: String,
    #[serde(rename = "toSlot")]
    pub to_slot: i32,
}

/// The map's entities in `key` order: the world's own dump where there is one, else worked out from the map.
pub fn entities(world: &World) -> Option<Vec<Rec>> {
    let mut list = match read(world) {
        Some(dump) => dump.entities,
        None => super::map_prefabs::find(world)?,
    };
    list.sort_by(|a, b| a.key.cmp(&b.key));
    Some(list)
}

fn read(world: &World) -> Option<Dump> {
    let path = crate::truth::per_world::require(world, "mapspawn")?;
    let text = std::fs::read_to_string(&path).map_err(|e| tracing::warn!("fresh map entities off: {}: {e}", path.display())).ok()?;
    let dump: Dump = serde_json::from_str(&text).map_err(|e| tracing::warn!("fresh map entities off: {}: {e}", path.display())).ok()?;
    let w = world.resource::<crate::world::WorldInfo>();
    if (dump.seed, dump.size) != (w.seed, w.size) {
        tracing::warn!("fresh map entities off: data is for world {}/{}, this is {}/{}", dump.seed, dump.size, w.seed, w.size);
        return None;
    }
    Some(dump)
}

/// The scene GameObject path of each map entity by key; without it a save load's map entities keep
/// their prefab path.
pub fn go_paths(world: &World) -> HashMap<String, String> {
    entities(world).unwrap_or_default().into_iter().filter_map(|r| Some((r.key, r.go_path?))).collect()
}

/// ServerMgr's `SaveRestore.SpawnMapEntities(FindMapEntities())` on a world no save
/// loaded — each `SpawnAsMapEntity` (Spawn → ServerInit), then each `PostMapEntitySpawn`.
pub fn spawn_fresh(world: &mut World) {
    let Some(list) = entities(world) else { return };
    let mut placed: Vec<(usize, Entity)> = Vec::new();
    for (k, r) in list.iter().enumerate() {
        if r.skip.is_some() {
            continue;
        }
        let stored = super::bounds::StoredRotation::new(rsf_physics::quat(r.rot[0], r.rot[1], r.rot[2], r.rot[3]));
        let pos = Vec3::new(r.pos[0], r.pos[1], r.pos[2]);
        let scale = r.scale.map_or(Vec3::new(1.0, 1.0, 1.0), |s| Vec3::new(s[0], s[1], s[2]));
        let euler = stored.euler;
        let fields = SceneFields {
            go_path: r.go_path.clone(),
            vending_orders: r.vending_orders.clone(),
            translation_token: r.translation_token.clone(),
            io_slots: r.io_slots.clone(),
        };
        // the DisableSave ones are never saved (SaveRestore.ClearMapEntities keeps them)
        let e = if r.kept {
            super::spawn::create_entity_scaled(world, r.prefab_id, pos, euler, scale, (stored, SceneSpawned, fields, crate::persist::save_list::Unsaved))
        } else {
            super::spawn::create_entity_scaled(world, r.prefab_id, pos, euler, scale, (stored, SceneSpawned, fields))
        };
        if let Some(e) = e {
            super::init_flags::scene_access_level(world, e, r.flags);
            placed.push((k, e));
        }
    }
    let ids: HashMap<&str, u64> = placed
        .iter()
        .filter_map(|&(k, e)| Some((list[k].key.as_str(), world.get::<Networkable>(e)?.id.0)))
        .collect();
    let mut wires: Vec<(u64, usize, u64, i32)> = Vec::new();
    for &(k, e) in &placed {
        let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { continue };
        for w in &list[k].io_outputs {
            if let Some(&to) = ids.get(w.to.as_str()) {
                wires.push((id, w.slot, to, w.to_slot));
            }
        }
    }
    let linked = crate::io::map_wires::wire_map(world, &wires);
    let all: Vec<Entity> = placed.iter().map(|&(_, e)| e).collect();
    super::init_flags::attach_shopkeepers(world, &all);
    super::map_post::update_floor_positions(world, &all);
    let by_key: HashMap<&str, Entity> = placed.iter().map(|&(k, e)| (list[k].key.as_str(), e)).collect();
    for &(k, e) in &placed {
        crate::io::map_wires::post_map_entity_spawn(world, e);
        super::map_post::elevator_static(world, e);
        crate::vehicle::zipline::post_map_entity_spawn(world, e);
        if let Some(mic) = super::map_post::microphone_stand(world, e) {
            let measured = crate::io::map_wires::measured_chain(world, &list[k].key).unwrap_or_default();
            let measured: Vec<Entity> = measured.iter().filter_map(|s| by_key.get(s.as_str()).copied()).collect();
            let n = crate::io::map_wires::chain_speakers(world, e, mic, &measured);
            tracing::debug!("map microphone stand: {n} speakers chained");
        }
    }
    tracing::info!("fresh map entities: {}/{} spawned, {linked}/{} wires", placed.len(), list.len(), wires.len());
}

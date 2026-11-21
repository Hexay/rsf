//! `<rsf.truth>/children.json` (tools/truth ChildrenDump): per root prefab, the entities its spawn
//! creates, each with its disk save, its pose relative to its parent (or to the root when
//! unparented) and whether it died with the root.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Reader};
use serde::Deserialize;

use crate::Error;
use crate::entity::visibility::LIMBO_GROUP;
use crate::truth::Prefabs;

/// Where a child hangs: on the root or an earlier child, at `bone`; or loose (`None`), posed
/// relative to the root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attach {
    /// 0 = the root, k = the k-th child (1-based).
    Parent { index: usize, bone: u32 },
    Loose,
}

#[derive(Debug, Clone)]
pub struct ChildDef {
    pub prefab: u32,
    pub attach: Attach,
    pub pos: Vec3,
    pub rot: Quat,
    /// The network group vanilla gave it, when that is a special (non-grid) group.
    pub special_group: Option<u32>,
    /// `enableSaving`: a saved child comes back with its parent's save.
    pub saved: bool,
    pub dies_with_root: bool,
    /// A `MapMarker`: the one kind of unsaved child vanilla's types make again when their
    /// parent loads (`PostServerLoad`; vending machines, hackable crates).
    pub marker: bool,
    /// Not spawned from the template: an item's held entity (Limbo, made by the item system when
    /// loot fills a container or an NPC is kitted).
    pub skip: bool,
    /// Nested in the root's prefab: spawned after the root and parented after its first snapshot
    /// (`BaseEntity.OnParentSpawning`), which therefore has no parent but the local pose.
    pub embedded: bool,
    /// Its `Save(forDisk)`.
    pub disk: ProtoEntity,
}

/// Root prefab → the children its spawn creates, in net id (creation) order.
#[derive(Resource, Debug, Clone, Default)]
pub struct ChildTemplates(pub HashMap<u32, Arc<Vec<ChildDef>>>);

impl ChildTemplates {
    pub fn get(&self, prefab: u32) -> Option<Arc<Vec<ChildDef>>> {
        self.0.get(&prefab).cloned()
    }
}

#[derive(Deserialize)]
struct RawChild {
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    parent: i64,
    bone: u32,
    pos: [f32; 3],
    rot: [f32; 4],
    group: Option<u32>,
    saved: bool,
    #[serde(rename = "diesWithRoot", default)]
    dies_with_root: bool,
    #[serde(default)]
    embedded: bool,
    save: String,
}

#[derive(Deserialize)]
struct RawPrefab {
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    children: Vec<RawChild>,
}

#[derive(Deserialize)]
struct Raw {
    prefabs: Vec<RawPrefab>,
}

/// Groups below the grid's `startID` (global, Limbo) are not positional.
const GRID_START: u32 = 1024;

fn decode(hex: &str) -> Result<ProtoEntity, Error> {
    let bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("children.json: save hex: {e}"))?;
    let mut e = ProtoEntity::default();
    let mut r = Reader::new(&bytes, Limits::NONE);
    rsf_proto::merge_len(&mut e, &mut r, bytes.len(), false).map_err(|e| format!("children.json: save: {e}"))?;
    Ok(e)
}

fn child(c: RawChild, prefabs: &Prefabs) -> Result<ChildDef, Error> {
    let info = prefabs.get(c.prefab_id);
    Ok(ChildDef {
        prefab: c.prefab_id,
        attach: match c.parent {
            i if i >= 0 => Attach::Parent { index: i as usize, bone: c.bone },
            _ => Attach::Loose,
        },
        pos: rsf_physics::v3(c.pos[0], c.pos[1], c.pos[2]),
        rot: rsf_physics::quat(c.rot[0], c.rot[1], c.rot[2], c.rot[3]),
        special_group: c.group.filter(|&g| g < GRID_START),
        saved: c.saved,
        dies_with_root: c.dies_with_root,
        marker: info.is_some_and(|p| p.is("MapMarker")),
        skip: info.is_none_or(|p| p.is("HeldEntity")) || c.group == Some(LIMBO_GROUP),
        embedded: c.embedded,
        disk: decode(&c.save)?,
    })
}

impl ChildTemplates {
    pub fn from_json(json: &str, prefabs: &Prefabs) -> Result<Self, Error> {
        let raw: Raw = serde_json::from_str(json).map_err(|e| format!("children.json: {e}"))?;
        let mut out = HashMap::new();
        for p in raw.prefabs {
            let mut defs = p.children.into_iter().map(|c| child(c, prefabs)).collect::<Result<Vec<_>, _>>()?;
            if prefabs.get(p.prefab_id).is_some_and(|r| crate::deep_sea_markers::ROOTS.iter().any(|t| r.is(t))) {
                defs.iter_mut().filter(|d| d.marker).for_each(|d| d.skip = true);
            }
            if defs.iter().any(|d| !d.skip) {
                out.insert(p.prefab_id, Arc::new(defs));
            }
        }
        Ok(Self(out))
    }
}

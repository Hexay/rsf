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
use crate::math::unity::transform::Local;
use crate::truth::Prefabs;

/// Where a child hangs: on the root or an earlier child, at `bone`; or loose (`None`), posed
/// relative to the root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attach {
    /// 0 = the root, k = the k-th child (1-based).
    Parent { index: usize, bone: u32 },
    Loose,
}

/// Where a `SetParent(worldPositionStays)` child stood in the world before it.
#[derive(Debug, Clone)]
pub enum Reparent {
    /// The nodes between it (or the point it was created at) and its parent entity (root first) and its local pose
    /// under the last; of a loose child, the nodes that place it.
    Nodes { via: Vec<Local>, local: Local },
    /// A seat on a bone: its `MountPointInfo.pos` (`seat_pose`).
    BoneSeat(Vec3),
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
    /// loot fills a container or an NPC is kitted), and a zipline's far end (`zipline::post_map_entity_spawn`).
    pub skip: bool,
    /// Nested in the root's prefab: spawned after the root and parented after its first snapshot
    /// (`BaseEntity.OnParentSpawning`), which therefore has no parent but the local pose.
    pub embedded: bool,
    /// See `prefab_pos`; `None` when the dump has no prefab pose.
    pub nested_at: Option<Vec3>,
    /// An embedded child under non-entity nodes, a seat on a bone or a marketplace's terminal: `SetParent(worldPositionStays)`
    /// re-derives its local position from the parent's spawn pose (children/spawn.rs `kept_local_pos`).
    pub reparent: Option<Reparent>,
    /// The k-th child (1-based) whose `NPCShopKeeper.machine` this shop machine is in the root's prefab.
    pub keeper: Option<usize>,
    /// Its `Save(forDisk)`.
    pub disk: ProtoEntity,
}

impl ChildDef {
    /// Where its GameObject stands in the root's prefab; `pos` is where its entity stood once spawned (a buoy on the water).
    pub fn prefab_pos(&self) -> Vec3 {
        self.nested_at.unwrap_or(self.pos)
    }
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
    prefab: Option<RawPrefabPose>,
    save: String,
}

#[derive(Deserialize)]
struct RawPrefabPose {
    via: Vec<[f32; 10]>,
    local: [f32; 7],
}

fn local(p: [f32; 3], q: [f32; 4], s: [f32; 3]) -> Local {
    Local { position: rsf_physics::v3(p[0], p[1], p[2]), rotation: rsf_physics::quat(q[0], q[1], q[2], q[3]), scale: rsf_physics::v3(s[0], s[1], s[2]) }
}

/// The nodes from the root down to the child.
fn chain(p: &RawPrefabPose) -> Vec<Local> {
    let node = |n: &[f32; 10]| local([n[0], n[1], n[2]], [n[3], n[4], n[5], n[6]], [n[7], n[8], n[9]]);
    let l = p.local;
    p.via.iter().map(node).chain([local([l[0], l[1], l[2]], [l[3], l[4], l[5], l[6]], [1.0; 3])]).collect()
}

fn reparent(p: RawPrefabPose) -> Option<Reparent> {
    let mut via = chain(&p);
    let local = via.pop()?;
    (!via.is_empty()).then_some(Reparent::Nodes { via, local })
}

#[derive(Deserialize)]
struct RawPrefab {
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    children: Vec<RawChild>,
}

#[derive(Deserialize)]
struct Raw {
    /// Where the dump spawned each root, unturned.
    #[serde(default)]
    origin: [f32; 3],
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

/// A nested child that left the root (`EntityParentSettings`): its nodes, if the dump at `origin` has it where they put it.
fn detached(p: &RawPrefabPose, disk: &ProtoEntity, origin: [f32; 3]) -> Option<Reparent> {
    use crate::math::unity::transform::world_position;
    let mut via = chain(p);
    let at = &disk.base_entity.as_ref()?.pos;
    let root = local(origin, [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let stood = world_position(&std::iter::once(root).chain(via.iter().copied()).collect::<Vec<_>>());
    let local = via.pop()?;
    (stood == rsf_physics::v3(at.x, at.y, at.z)).then_some(Reparent::Nodes { via, local })
}

fn child(c: RawChild, prefabs: &Prefabs, origin: [f32; 3]) -> Result<ChildDef, Error> {
    let info = prefabs.get(c.prefab_id);
    let disk = decode(&c.save)?;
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
        skip: info.is_none_or(|p| p.is("HeldEntity") || p.is("ZiplineArrivalPoint")) || c.group == Some(LIMBO_GROUP),
        embedded: c.embedded,
        nested_at: c.prefab.as_ref().map(|p| crate::math::unity::transform::world_position(&chain(p))),
        reparent: c.prefab.and_then(|p| if c.parent < 0 { detached(&p, &disk, origin) } else { reparent(p) }),
        keeper: None,
        disk,
    })
}

/// Pairs each seat on a bone with its mount point: `BaseVehicle` spawns `mountPoints` in order.
fn bone_seats(defs: &mut [ChildDef], root: &crate::truth::PrefabInfo, prefabs: &Prefabs) {
    let Some(v) = &root.fields.vehicle else { return };
    let mut points: Vec<_> = v.mount_points.iter().filter(|m| !m.bone.is_empty()).collect();
    for d in defs.iter_mut().filter(|d| !d.embedded && matches!(d.attach, Attach::Parent { index: 0, bone } if bone != 0)) {
        if let Some(i) = points.iter().position(|m| prefabs.id_of(&m.prefab) == Some(d.prefab)) {
            let [x, y, z] = points.remove(i).pos;
            d.reparent = Some(Reparent::BoneSeat(rsf_physics::v3(x, y, z)));
        }
    }
}

/// A marketplace's terminals are created at its `terminalPoints`, in order, and parented with `worldPositionStays`.
fn terminal_points(defs: &mut [ChildDef], root: u32, prefabs: &Prefabs) {
    for (d, p) in defs.iter_mut().zip(prefabs.field_poses.all(root, "terminalPoints")) {
        d.reparent = p.as_ref().map(|p| {
            let local = Local { position: p.position, rotation: p.rotation, scale: Vec3::ONE };
            Reparent::Nodes { via: Vec::new(), local }
        });
    }
}

/// The dump's keepers had linked their machines when it saved them: `attachedNpc` names the keeper by its id there.
fn shop_machines(defs: &mut [ChildDef]) {
    let id = |d: &ChildDef| d.disk.base_networkable.as_ref().map(|n| n.uid);
    let keepers: Vec<_> = defs.iter().map(|d| d.disk.shop_keeper.as_ref().and_then(|_| id(d))).collect();
    for d in defs {
        let npc = d.disk.npc_vending_machine.as_ref().map(|m| m.attached_npc);
        d.keeper = npc.and_then(|n| keepers.iter().position(|k| *k == Some(n))).map(|i| i + 1);
    }
}

impl ChildTemplates {
    /// Gotcha: reads `prefabs.field_poses`, so load that table first.
    pub fn from_json(json: &str, prefabs: &Prefabs) -> Result<Self, Error> {
        let raw: Raw = serde_json::from_str(json).map_err(|e| format!("children.json: {e}"))?;
        let mut out = HashMap::new();
        for p in raw.prefabs {
            let mut defs = p.children.into_iter().map(|c| child(c, prefabs, raw.origin)).collect::<Result<Vec<_>, _>>()?;
            if let Some(root) = prefabs.get(p.prefab_id) {
                bone_seats(&mut defs, root, prefabs);
            }
            terminal_points(&mut defs, p.prefab_id, prefabs);
            shop_machines(&mut defs);
            if prefabs.get(p.prefab_id).is_some_and(|r| crate::deep_sea_markers::ROOTS.iter().any(|t| r.is(t))) {
                defs.iter_mut().filter(|d| d.marker).for_each(|d| d.skip = true);
            }
            // the dumped wagon's own draw: `engine::wagon_crates::spawn` makes the crates
            if prefabs.get(p.prefab_id).is_some_and(|r| r.is(crate::vehicle::engine::wagon_crates::CLASS)) {
                defs.iter_mut().filter(|d| !d.embedded).for_each(|d| d.skip = true);
            }
            if defs.iter().any(|d| !d.skip) {
                out.insert(p.prefab_id, Arc::new(defs));
            }
        }
        Ok(Self(out))
    }
}

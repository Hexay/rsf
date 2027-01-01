//! The walk from a prefab root to its colliders and terrain-ignore volumes.

use std::collections::{HashMap, HashSet};

use rsf_assets::Value;

use super::{PartShape, PreventTag, Trs};
use super::behaviours::{
    self, IgnoreTrigger, TerrainVolume, collider_flags, destroy_kind, monument_name, monument_tag, realmed_server_collider,
};
use super::creation_order::CreationKey;
use super::destroy::DestroyKind;
use super::components::{
    CLASS_BOX_COLLIDER, CLASS_CAPSULE_COLLIDER, CLASS_GAMEOBJECT, CLASS_MESH_COLLIDER,
    CLASS_MONOBEHAVIOUR, CLASS_RECT_TRANSFORM, CLASS_SPHERE_COLLIDER, CLASS_TRANSFORM, primitive,
    trs,
};
use super::walk::{BiomeWalk, RawKind, RawPart, Site, Skipped, Sources};
use crate::layers::layer::PREVENT_BUILDING;

/// A cycle guard for malformed hierarchies, not a filter (rust-map-explorer's corpus.rs uses 24).
const MAX_DEPTH: usize = 24;
/// `m_Tag` of `IgnoreWireCheck`: 20000 + its index in globalgamemanagers' TagManager (26139947).
const IGNORE_WIRE_CHECK: i64 = 20026;

type Collider<'v> = (i64, i32, Value<'v>);
type Destroyers = Vec<(DestroyKind, Vec<Trs>)>;

/// A GameObject the walk has yet to visit, with what it inherits from its parents.
struct Node {
    id: i64,
    chain: Vec<Trs>,
    depth: usize,
    inherited: Vec<u16>,
    entity: u8,
    door: u8,
    /// `RawPart::key`'s levels from the root down.
    names: Vec<super::walk::Level>,
    /// Sibling indices from the root down (`CreationKey`).
    sib: Vec<u16>,
    biome: Option<(u16, u8)>,
}

impl Sources<'_> {
    /// Every enabled collider under the GameObject at `root` (triggers as `RawKind::Trigger`), every
    /// `TerrainCollisionTrigger` volume and every enabled Prevent_Building collider (triggers
    /// too), skipping inactive subtrees; and the destroying components (`destroy`) with their
    /// GameObjects' chains, which `RawPart::destroyers` index; and the `BiomeVisuals` switches,
    /// whose inactive variants it walks too.
    pub(super) fn walk(&self, root: Site, skipped: &mut Skipped) -> (Vec<RawPart>, Destroyers, BiomeWalk) {
        let mut out = Vec::new();
        let mut removed = HashSet::new();
        let mut destroyers = Vec::new();
        let mut switches = self.biome_switches(root);
        let mut stack = vec![Node { id: root.path_id(), chain: Vec::new(), depth: 0, inherited: Vec::new(), entity: 0, door: 0, names: Vec::new(), sib: Vec::new(), biome: None }];
        let mut seen = HashSet::new();
        let mut door_roots: Option<(HashSet<i64>, HashSet<i64>)> = None;
        while let Some(Node { id, chain, depth, mut inherited, mut entity, door, names, sib, biome }) = stack.pop() {
            if depth > MAX_DEPTH || !seen.insert(id) {
                continue;
            }
            let go_site = root.with_path_id(id);
            let Some((CLASS_GAMEOBJECT, go)) = self.read(go_site) else {
                continue;
            };
            let door = match &door_roots {
                Some((c, _)) if c.contains(&id) => 1,
                Some((_, b)) if b.contains(&id) => 2,
                _ => door,
            };
            // Prefab roots are stored deactivated in the scene bundles; spawning activates them.
            let active = depth == 0 || go.get("m_IsActive").and_then(Value::as_i64).unwrap_or(1) != 0;
            let variant = switches.enter(id, active);
            if !active && variant.is_none() {
                skipped.inactive_objects += 1;
                continue;
            }
            let biome = variant.or(biome);
            let layer = go.get("m_Layer").and_then(Value::as_i64).unwrap_or(0) as u8;
            let components: Vec<i64> = go
                .get("m_Component")
                .and_then(Value::as_array)
                .unwrap_or(&[])
                .iter()
                .filter_map(|e| match e.get("component") {
                    Some(Value::Pptr(0, id)) => Some(*id),
                    _ => None,
                })
                .collect();
            let mut own_chain = chain;
            let mut colliders: Vec<Collider<'_>> = Vec::new();
            let mut children = Vec::new();
            let mut volume = TerrainVolume::default();
            let mut tag = None;
            let mut info = None;
            let mut kinds = Vec::new();
            let mut is_entity = false;
            for &comp in &components {
                let Some((class, v)) = self.read(root.with_path_id(comp)) else {
                    continue;
                };
                match class {
                    CLASS_TRANSFORM | CLASS_RECT_TRANSFORM => {
                        if depth > 0 {
                            own_chain.push(trs(&v));
                        }
                        let mut named: HashMap<String, u16> = HashMap::new();
                        let start = children.len();
                        for (at, child) in v.get("m_Children").and_then(Value::as_array).unwrap_or(&[]).iter().enumerate() {
                            let Value::Pptr(0, t) = child else { continue };
                            if let Some((_, tv)) = self.read(root.with_path_id(*t))
                                && let Some(Value::Pptr(0, child_go)) = tv.get("m_GameObject")
                            {
                                let name = self.name(root.with_path_id(*child_go));
                                let n = named.entry(name.clone()).or_default();
                                children.push(((name, *n, 0), *child_go, at as u16));
                                *n += 1;
                            }
                        }
                        for ((name, _, all), _, _) in &mut children[start..] {
                            *all = named[name.as_str()];
                        }
                    }
                    CLASS_BOX_COLLIDER | CLASS_SPHERE_COLLIDER | CLASS_CAPSULE_COLLIDER | CLASS_MESH_COLLIDER => {
                        colliders.push((comp, class, v))
                    }
                    CLASS_MONOBEHAVIOUR => {
                        removed.extend(realmed_server_collider(&v));
                        volume.note(&v);
                        tag = tag.or_else(|| monument_tag(&v));
                        info = info.or_else(|| collider_flags(&v));
                        kinds.extend(destroy_kind(&v, || self.script(go_site, &v)));
                        is_entity |= behaviours::is_entity(&v);
                        if depth == 0 && door_roots.is_none() {
                            door_roots = super::door_groups::door_roots(&v);
                        }
                    }
                    _ => {}
                }
            }
            if depth > 0 && is_entity && entity == 0 {
                entity = own_chain.len().min(u8::MAX as usize) as u8;
            }
            for kind in kinds {
                inherited.push(destroyers.len() as u16);
                destroyers.push((kind, own_chain.clone()));
            }
            stack.extend(children.into_iter().map(|(level, c, at)| Node {
                sib: sib.iter().copied().chain([at]).collect(),
                id: c,
                chain: own_chain.clone(),
                depth: depth + 1,
                inherited: inherited.clone(),
                entity,
                door,
                names: names.iter().cloned().chain([level.clone()]).collect(),
                biome,
            }));
            // an added collider (comp 0) lands after the GameObject's components
            let first_collider = colliders.first().map(|c| c.0);
            let order = |comp: i64| {
                let at = components.iter().position(|&c| c == comp).unwrap_or(components.len());
                let late = volume.takes_trigger() && (comp == 0 || Some(comp) == first_collider);
                CreationKey::new(&sib, at as u16, late)
            };
            let part = |shape, mesh, exclude_layers, kind, comp| RawPart {
                order: order(comp),
                layer,
                exclude_layers,
                chain: own_chain.clone(),
                shape,
                mesh,
                kind,
                material: None,
                destroyers: inherited.clone(),
                entity,
                door,
                key: (names.clone(), u8::MAX),
                biome,
            };
            let first = colliders.first().map(|(c, k, _)| (*c, *k));
            let water = match volume.water_trigger(first) {
                Some(IgnoreTrigger::Added(shape)) => Some((0, shape, None)),
                Some(IgnoreTrigger::Resized(comp, shape)) => Some((comp, shape, None)),
                Some(IgnoreTrigger::Collider(comp)) => colliders
                    .first()
                    .and_then(|(_, class, v)| self.shape_of(go_site, *class, v, skipped))
                    .map(|(shape, mesh)| (comp, shape, mesh)),
                None => None,
            };
            out.extend(water.map(|(comp, shape, mesh)| (comp, part(shape, mesh, 0, RawKind::WaterIgnore, comp))));
            // EnvironmentVolume's collider is a trigger: each volume is in the trigger set too.
            let mut volume_part = |comp, shape, mesh| {
                out.push((comp, part(shape, mesh, 0, RawKind::TerrainIgnore, comp)));
                out.push((comp, part(shape, mesh, 0, RawKind::Trigger, comp)));
            };
            let trigger = volume.trigger(first);
            let trigger_comp = match trigger {
                Some(IgnoreTrigger::Added(shape)) => {
                    volume_part(0, shape, None);
                    None
                }
                Some(IgnoreTrigger::Resized(comp, shape)) => {
                    volume_part(comp, shape, None);
                    Some(comp)
                }
                Some(IgnoreTrigger::Collider(comp)) => {
                    if let Some((_, class, v)) = colliders.iter().find(|(c, _, _)| *c == comp)
                        && let Some((shape, mesh)) = self.shape_of(go_site, *class, v, skipped)
                    {
                        volume_part(comp, shape, mesh);
                    }
                    Some(comp)
                }
                None => None,
            };
            // TODO: autoFindMonument (a null AttachedMonument takes the closest map monument at
            // runtime) — only offshore oil rigs and underwater labs use it.
            let monument = tag
                .flatten()
                .and_then(|r| self.locate(go_site, r))
                .and_then(|s| self.read(s))
                .and_then(|(_, v)| monument_name(&v))
                .unwrap_or_default();
            // the key's ordinal counts the colliders the server keeps (RealmedCollider strips one)
            let live: Vec<i64> = colliders.iter().map(|c| c.0).filter(|c| !removed.contains(c)).collect();
            for (comp, class, v) in colliders {
                let ordinal = live.iter().position(|&c| c == comp).map_or(u8::MAX, |i| i as u8);
                if Some(comp) == trigger_comp {
                    continue;
                }
                if v.get("m_Enabled").and_then(Value::as_i64).unwrap_or(1) == 0 {
                    skipped.disabled += 1;
                    continue;
                }
                let is_trigger = v.get("m_IsTrigger").and_then(Value::as_i64).unwrap_or(0) != 0;
                let Some((shape, mesh)) = self.shape_of(go_site, class, &v, skipped) else {
                    continue;
                };
                // Solid Prevent_Building colliders also carry the tag: they go in both lists.
                if layer == PREVENT_BUILDING {
                    let ignore_wire_check = go.get("m_Tag").and_then(Value::as_i64) == Some(IGNORE_WIRE_CHECK);
                    let tag = PreventTag { monument: monument.clone(), flags: info.unwrap_or(0), ignore_wire_check, placement: 0 };
                    out.push((comp, part(shape, mesh, 0, RawKind::PreventBuilding(tag), comp)));
                }
                if is_trigger {
                    skipped.triggers += 1;
                    out.push((comp, part(shape, mesh, 0, RawKind::Trigger, comp)));
                    continue;
                }
                let exclude_layers = v
                    .get("m_ExcludeLayers")
                    .and_then(|b| b.get("m_Bits"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32;
                let material = v.get("m_Material").and_then(Value::as_asset_ref).and_then(|r| self.locate(go_site, r));
                let key = (names.clone(), ordinal);
                out.push((comp, RawPart { material, key, ..part(shape, mesh, exclude_layers, RawKind::Solid, comp) }));
            }
        }
        let before = out.len();
        out.retain(|(comp, _)| !removed.contains(comp));
        skipped.realmed += before - out.len();
        let asleep = |p: &RawPart| p.biome.is_some_and(|(s, v)| !switches.switches[usize::from(s)].variants[usize::from(v)].active);
        let (mut variant_parts, parts): (Vec<RawPart>, Vec<RawPart>) = out.into_iter().map(|(_, part)| part).partition(asleep);
        variant_parts.sort_by(|a, b| a.order.cmp(&b.order));
        (parts, destroyers, BiomeWalk { switches: switches.switches, variant_parts })
    }

    /// A collider component's shape: a primitive's own, or a MeshCollider's mesh (by site).
    fn shape_of(&self, go_site: Site, class: i32, v: &Value<'_>, skipped: &mut Skipped) -> Option<(PartShape, Option<Site>)> {
        if let Some(shape) = primitive(class, v) {
            return Some((shape, None));
        }
        let Some(site) = v
            .get("m_Mesh")
            .and_then(Value::as_asset_ref)
            .and_then(|r| self.locate_mesh(go_site, r))
        else {
            skipped.null_meshes += 1;
            return None;
        };
        let convex = v.get("m_Convex").and_then(Value::as_i64).unwrap_or(0) != 0;
        Some((PartShape::Mesh { mesh: 0, convex }, Some(site)))
    }
}

//! The walk from a prefab root to its colliders and terrain-ignore volumes.

use std::collections::HashSet;

use rustmap_assets::object::Value;

use super::PartShape;
use super::Trs;
use super::behaviours::{
    IgnoreTrigger, TerrainVolume, monument_name, monument_tag, realmed_remove,
    realmed_server_collider,
};
use super::components::{
    CLASS_BOX_COLLIDER, CLASS_CAPSULE_COLLIDER, CLASS_GAMEOBJECT, CLASS_MESH_COLLIDER,
    CLASS_MONOBEHAVIOUR, CLASS_RECT_TRANSFORM, CLASS_SPHERE_COLLIDER, CLASS_TRANSFORM, primitive,
    trs,
};
use super::walk::{RawKind, RawPart, Site, Skipped, Sources};
use crate::layers::layer::PREVENT_BUILDING;

/// A cycle guard for malformed hierarchies, not a filter (rustmap-assets corpus.rs uses 24).
const MAX_DEPTH: usize = 24;

/// `m_Tag` of "Server Cull": custom tags are 20000 + their TagManager index (6 in 26139947's
/// globalgamemanagers).
const TAG_SERVER_CULL: i64 = 20006;

type Collider = (i64, i32, Value);

fn is_collider(class: i32) -> bool {
    matches!(class, CLASS_BOX_COLLIDER | CLASS_SPHERE_COLLIDER | CLASS_CAPSULE_COLLIDER | CLASS_MESH_COLLIDER)
}

impl Sources {
    /// Every enabled, non-trigger collider under the GameObject at `root`, every
    /// `TerrainCollisionTrigger` volume and every enabled Prevent_Building collider (triggers
    /// too), skipping inactive subtrees.
    pub(super) fn walk(&mut self, root: Site, skipped: &mut Skipped) -> Vec<RawPart> {
        let mut out = Vec::new();
        let mut removed = HashSet::new();
        let mut removed_objects = HashSet::new();
        let mut stack = vec![(root.path_id(), Vec::<Trs>::new(), 0usize, Vec::<i64>::new())];
        let mut seen = HashSet::new();
        while let Some((id, chain, depth, mut ancestors)) = stack.pop() {
            if depth > MAX_DEPTH || !seen.insert(id) {
                continue;
            }
            let go_site = root.with_path_id(id);
            let Some((CLASS_GAMEOBJECT, go)) = self.read(go_site) else {
                continue;
            };
            // Prefab roots are stored deactivated in the scene bundles; spawning activates them.
            if depth > 0 && go.get("m_IsActive").and_then(Value::as_i64).unwrap_or(1) == 0 {
                skipped.inactive_objects += 1;
                continue;
            }
            ancestors.push(id);
            // port: PrefabPreProcess.ProcessObject — a server strips every component of a
            // "Server Cull" GameObject; its children stay.
            let culled = go.get("m_Tag").and_then(Value::as_i64) == Some(TAG_SERVER_CULL);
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
            let mut colliders: Vec<Collider> = Vec::new();
            let mut children = Vec::new();
            let mut volume = TerrainVolume::default();
            let mut tag = None;
            for comp in components {
                let Some((class, v)) = self.read(root.with_path_id(comp)) else {
                    continue;
                };
                match class {
                    CLASS_TRANSFORM | CLASS_RECT_TRANSFORM => {
                        if depth > 0 {
                            own_chain.push(trs(&v));
                        }
                        for child in v.get("m_Children").and_then(Value::as_array).unwrap_or(&[]) {
                            let Value::Pptr(0, t) = child else { continue };
                            if let Some((_, tv)) = self.read(root.with_path_id(*t))
                                && let Some(Value::Pptr(0, child_go)) = tv.get("m_GameObject")
                            {
                                children.push(*child_go);
                            }
                        }
                    }
                    _ if culled => skipped.server_cull += usize::from(is_collider(class)),
                    CLASS_BOX_COLLIDER | CLASS_SPHERE_COLLIDER | CLASS_CAPSULE_COLLIDER | CLASS_MESH_COLLIDER => {
                        colliders.push((comp, class, v))
                    }
                    CLASS_MONOBEHAVIOUR => {
                        removed.extend(realmed_server_collider(&v));
                        if let Some((objects, components)) = realmed_remove(&v) {
                            removed_objects.extend(objects);
                            removed.extend(components);
                        }
                        volume.note(&v);
                        tag = tag.or_else(|| monument_tag(&v));
                    }
                    _ => {}
                }
            }
            stack.extend(children.into_iter().map(|c| (c, own_chain.clone(), depth + 1, ancestors.clone())));
            let part = |shape, mesh, exclude_layers, kind| {
                (ancestors.clone(), RawPart {
                    layer,
                    exclude_layers,
                    chain: own_chain.clone(),
                    shape,
                    mesh,
                    kind,
                })
            };
            let trigger = volume.trigger(colliders.first().map(|(c, k, _)| (*c, *k)));
            let trigger_comp = match trigger {
                Some(IgnoreTrigger::Added(shape)) => {
                    out.push((0, part(shape, None, 0, RawKind::TerrainIgnore)));
                    None
                }
                Some(IgnoreTrigger::Resized(comp, shape)) => {
                    out.push((comp, part(shape, None, 0, RawKind::TerrainIgnore)));
                    Some(comp)
                }
                Some(IgnoreTrigger::Collider(comp)) => {
                    if let Some((_, class, v)) = colliders.iter().find(|(c, _, _)| *c == comp)
                        && let Some((shape, mesh)) = self.shape_of(go_site, *class, v, skipped)
                    {
                        out.push((comp, part(shape, mesh, 0, RawKind::TerrainIgnore)));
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
            for (comp, class, v) in colliders {
                if Some(comp) == trigger_comp {
                    continue;
                }
                if v.get("m_Enabled").and_then(Value::as_i64).unwrap_or(1) == 0 {
                    skipped.disabled += 1;
                    continue;
                }
                let is_trigger = v.get("m_IsTrigger").and_then(Value::as_i64).unwrap_or(0) != 0;
                // DeployVolume's overlaps collide with triggers; only Prevent_Building ones are kept.
                if is_trigger && layer != PREVENT_BUILDING {
                    skipped.triggers += 1;
                    continue;
                }
                let Some((shape, mesh)) = self.shape_of(go_site, class, &v, skipped) else {
                    continue;
                };
                // Solid Prevent_Building colliders also carry the tag: they go in both lists.
                if layer == PREVENT_BUILDING {
                    out.push((comp, part(shape, mesh, 0, RawKind::PreventBuilding(monument.clone()))));
                }
                if is_trigger {
                    continue;
                }
                let exclude_layers = v
                    .get("m_ExcludeLayers")
                    .and_then(|b| b.get("m_Bits"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32;
                out.push((comp, part(shape, mesh, exclude_layers, RawKind::Solid)));
            }
        }
        let before = out.len();
        out.retain(|(comp, (ancestors, _))| {
            !removed.contains(comp) && !ancestors.iter().any(|a| removed_objects.contains(a))
        });
        skipped.realmed += before - out.len();
        out.into_iter().map(|(_, (_, part))| part).collect()
    }

    /// A collider component's shape: a primitive's own, or a MeshCollider's mesh (by site).
    fn shape_of(&mut self, go_site: Site, class: i32, v: &Value, skipped: &mut Skipped) -> Option<(PartShape, Option<Site>)> {
        if let Some(shape) = primitive(class, v) {
            return Some((shape, None));
        }
        let Some(site) = v
            .get("m_Mesh")
            .and_then(Value::as_asset_ref)
            .and_then(|r| self.locate(go_site, r))
        else {
            skipped.null_meshes += 1;
            return None;
        };
        let convex = v.get("m_Convex").and_then(Value::as_i64).unwrap_or(0) != 0;
        Some((PartShape::Mesh { mesh: 0, convex }, Some(site)))
    }
}

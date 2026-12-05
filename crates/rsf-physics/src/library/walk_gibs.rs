//! A `ServerGib` prefab's pieces (`ServerGib.CreateGibs` over its `_gibSource`): each MeshRenderer
//! (inactive ones too, `GetComponentsInChildren` order) is one gib whose convex collider
//! (`PhysicsInit`) is its MeshCollider's mesh, else its MeshFilter's, in the gib's own frame (no
//! chain), with the prefab's `physicsMaterial`.

use rsf_assets::Value;

use super::PartShape;
use super::components::{CLASS_GAMEOBJECT, CLASS_MESH_COLLIDER, CLASS_MONOBEHAVIOUR, CLASS_TRANSFORM};
use super::walk::{RawKind, RawPart, Site, Sources};

const CLASS_MESH_RENDERER: i32 = 23;
const CLASS_MESH_FILTER: i32 = 33;
const MAX_DEPTH: usize = 24;

impl Sources<'_> {
    /// The pieces of the `ServerGib` prefab at `root` with their renderer names; `None` without a
    /// `_gibSource`. A renderer without a mesh keeps its slot with `mesh: None`.
    pub(super) fn walk_gib_source(&self, root: Site) -> Option<(Vec<RawPart>, Vec<String>)> {
        let (source, material) = self.gib_source(root)?;
        let mut out = (Vec::new(), Vec::new());
        self.visit_renderers(source, material, 0, &mut out);
        Some(out)
    }

    /// `_gibSource`'s GameObject and `physicsMaterial`, from the root's `ServerGib` component.
    fn gib_source(&self, root: Site) -> Option<(Site, Option<Site>)> {
        let (CLASS_GAMEOBJECT, go) = self.read(root)? else { return None };
        self.components(&go).into_iter().find_map(|c| {
            let site = root.with_path_id(c);
            let (CLASS_MONOBEHAVIOUR, v) = self.read(site)? else { return None };
            let source = self.locate(site, v.get("_gibSource")?.as_asset_ref()?)?;
            let material = v.get("physicsMaterial").and_then(Value::as_asset_ref).and_then(|r| self.locate(site, r));
            Some((source, material))
        })
    }

    fn components(&self, go: &Value<'_>) -> Vec<i64> {
        let list = go.get("m_Component").and_then(Value::as_array).unwrap_or(&[]);
        list.iter()
            .filter_map(|e| match e.get("component") {
                Some(Value::Pptr(0, id)) => Some(*id),
                _ => None,
            })
            .collect()
    }

    fn visit_renderers(&self, go_site: Site, material: Option<Site>, depth: usize, out: &mut (Vec<RawPart>, Vec<String>)) {
        let Some((CLASS_GAMEOBJECT, go)) = self.read(go_site) else { return };
        if depth > MAX_DEPTH {
            return;
        }
        let (mut renderer, mut filter, mut collider, mut children) = (false, None, None, Vec::new());
        for comp in self.components(&go) {
            let site = go_site.with_path_id(comp);
            let Some((class, v)) = self.read(site) else { continue };
            let mesh = || v.get("m_Mesh").and_then(Value::as_asset_ref).and_then(|r| self.locate_mesh(site, r));
            match class {
                CLASS_MESH_RENDERER => renderer = true,
                CLASS_MESH_FILTER => filter = Some(mesh()),
                CLASS_MESH_COLLIDER => collider = Some(mesh()),
                CLASS_TRANSFORM => {
                    for child in v.get("m_Children").and_then(Value::as_array).unwrap_or(&[]) {
                        let Value::Pptr(0, t) = child else { continue };
                        if let Some((_, tv)) = self.read(go_site.with_path_id(*t))
                            && let Some(Value::Pptr(0, child_go)) = tv.get("m_GameObject")
                        {
                            children.push(*child_go);
                        }
                    }
                }
                _ => {}
            }
        }
        if renderer {
            let mesh = collider.or(filter).flatten();
            let name = go.get("m_Name").and_then(Value::as_str).unwrap_or_default().to_owned();
            out.0.push(RawPart {
                layer: 0,
                exclude_layers: 0,
                chain: Vec::new(),
                shape: PartShape::Mesh { mesh: 0, convex: true },
                mesh,
                kind: RawKind::Solid,
                material,
                destroyers: Vec::new(),
                entity: 0,
                door: 0,
                key: (Vec::new(), u8::MAX),
                order: Default::default(),
                biome: None,
            });
            out.1.push(name);
        }
        for c in children {
            self.visit_renderers(go_site.with_path_id(c), material, depth + 1, out);
        }
    }
}

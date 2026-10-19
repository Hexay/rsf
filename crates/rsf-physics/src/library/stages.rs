//! `StagedDestructionEntityInfo` on a prefab root (ore nodes): each destruction stage's collider
//! meshes, which `StagedResourceEntity.UpdateStage` swaps into its `ResourceMeshColliders`.

use rustmap_assets::object::Value;

use super::components::{CLASS_GAMEOBJECT, CLASS_MONOBEHAVIOUR};
use super::walk::{Site, Sources};

impl Sources {
    /// Per stage, the mesh of each `StageCollider` (`None` where the reference is empty); empty
    /// when the root has no such attribute.
    pub(super) fn stage_meshes(&mut self, root: Site) -> Vec<Vec<Option<Site>>> {
        let Some((CLASS_GAMEOBJECT, go)) = self.read(root) else {
            return Vec::new();
        };
        let comps: Vec<i64> = go
            .get("m_Component")
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(|e| match e.get("component") {
                Some(Value::Pptr(0, id)) => Some(*id),
                _ => None,
            })
            .collect();
        for id in comps {
            let site = root.with_path_id(id);
            let Some((CLASS_MONOBEHAVIOUR, v)) = self.read(site) else {
                continue;
            };
            let Some(stages) = v.get("Stages").and_then(Value::as_array) else {
                continue;
            };
            return stages
                .iter()
                .map(|s| {
                    s.get("Colliders")
                        .and_then(Value::as_array)
                        .unwrap_or(&[])
                        .iter()
                        .map(|c| {
                            c.get("Mesh")
                                .and_then(Value::as_asset_ref)
                                .filter(|r| r.path_id != 0)
                                .and_then(|r| self.locate(site, r))
                        })
                        .collect()
                })
                .collect();
        }
        Vec::new()
    }
}

//! Server-side prefab preprocessing that removes colliders the bake kept (`IPrefabPreProcess`).

use super::ColliderLibrary;

impl ColliderLibrary {
    /// port: CollectibleEntity.PreProcess — serverside, `RemoveComponent(GetComponent<Collider>())`:
    /// the root's first collider. Ours drops the first root part (the bake keeps only enabled,
    /// non-trigger colliders, so a root trigger listed before it would make this the wrong one).
    /// False when prefab `id` has no root part or is staged.
    pub fn remove_root_collider(&mut self, id: u32) -> bool {
        if self.stages.contains_key(&id) {
            return false;
        }
        let Some(i) = self.prefabs.get(&id).and_then(|p| p.iter().position(|p| p.chain.is_empty())) else { return false };
        if let Some(p) = self.prefabs.get_mut(&id) {
            p.remove(i);
        }
        if let Some(v) = self.part_materials.get_mut(&id).filter(|v| i < v.len()) {
            v.remove(i);
        }
        self.surfaces.remove_part(id, i);
        if let Some(v) = self.reroots.get_mut(&id).filter(|v| i < v.len()) {
            v.remove(i);
        }
        true
    }
}

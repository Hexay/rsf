//! Server-side prefab preprocessing that removes colliders the bake kept (`IPrefabPreProcess`, and
//! colliders every server init disables).

use super::ColliderLibrary;

impl ColliderLibrary {
    /// port: CollectibleEntity.PreProcess — serverside, `RemoveComponent(GetComponent<Collider>())`:
    /// the root's first collider. Ours drops the first root part (the bake keeps only enabled,
    /// non-trigger colliders, so a root trigger listed before it would make this the wrong one).
    /// False when prefab `id` has no root part or is staged.
    // TODO(exact): leaves the creation ranks stale, so `creation_order` falls back to library order.
    pub fn remove_root_collider(&mut self, id: u32) -> bool {
        let Some(i) = self.prefabs.get(&id).and_then(|p| p.iter().position(|p| p.chain.is_empty())) else { return false };
        self.drop_part(id, i)
    }

    /// Drops prefab `id`'s part `i` with its per-part data and creation rank. False when there is no
    /// such part or the prefab is staged (its stage meshes index the parts).
    // Gotcha: door groups, bones, poses, sweeps and destroyers index parts too; callers' prefabs have none.
    pub fn remove_part(&mut self, id: u32, i: usize) -> bool {
        if !self.drop_part(id, i) {
            return false;
        }
        if let Some(c) = self.creation.get_mut(&id).filter(|c| i < c.solids.len()) {
            c.solids.remove(i);
        }
        true
    }

    /// Part `i` out of `prefabs` and its materials, reroot levels and paths.
    fn drop_part(&mut self, id: u32, i: usize) -> bool {
        if self.stages.contains_key(&id) || self.prefabs.get(&id).is_none_or(|p| i >= p.len()) {
            return false;
        }
        if let Some(p) = self.prefabs.get_mut(&id) {
            p.remove(i);
        }
        if let Some(v) = self.part_materials.get_mut(&id).filter(|v| i < v.len()) {
            v.remove(i);
        }
        if let Some(v) = self.reroots.get_mut(&id).filter(|v| i < v.len()) {
            v.remove(i);
        }
        if let Some(v) = self.paths.get_mut(&id).filter(|v| i < v.len()) {
            v.remove(i);
        }
        true
    }
}

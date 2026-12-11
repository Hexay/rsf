//! `VineSwingingTree.StumpCollider`: enabled in the prefab, disabled by `InitShared`, so a standing
//! vine tree has only its full-tree mesh (docs/physics/SEMANTICS.md § Vine tree stump).

use rsf_physics::library::{ColliderLibrary, PartShape};

use crate::truth::Prefabs;

/// port: VineSwingingTree.InitShared (`StumpCollider.enabled = false`): every vine prefab's stump
/// part leaves the library, the part at the field's path (fieldposes.json, the library's `.ppth`).
/// Returns how many went; none without `.ppth` or fieldposes.json.
// TODO: OnFallServer re-enables the stump for the fall; ours removes every collider (tree::on_died).
#[crate::probe::hit]
pub fn remove_stumps(lib: &mut ColliderLibrary, prefabs: &Prefabs) -> usize {
    let ids: Vec<u32> = prefabs.iter().filter(|i| i.is("VineSwingingTree")).map(|i| i.id).collect();
    let stump = |lib: &ColliderLibrary, id: u32| {
        let path = &prefabs.field_poses.get(id, "StumpCollider")?.path;
        let parts = lib.prefab(id)?;
        (0..parts.len()).find(|&i| matches!(parts[i].shape, PartShape::Mesh { .. }) && lib.part_path(id, i) == Some(path.as_str()))
    };
    ids.into_iter().filter(|&id| stump(lib, id).is_some_and(|i| lib.remove_part(id, i))).count()
}

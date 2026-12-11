//! Prefab collider parts by the vanilla field that references their GameObject: the field's path
//! (fieldposes.json) against the library's part paths (`.ppth`), the part itself or a descendant.
//! For fields vanilla `SetActive`s at runtime (docs/physics/SEMANTICS.md § Runtime collider toggles).

use bevy_ecs::prelude::*;
use rsf_physics::library::ColliderLibrary;

/// The GameObject paths `field` references on prefab `id` (an array field's every element);
/// `None` before the `Prefabs` resource exists.
pub fn paths(world: &World, id: u32, field: &str) -> Option<Vec<String>> {
    let prefabs = world.get_resource::<crate::truth::Prefabs>()?;
    Some(prefabs.field_poses.all(id, field).iter().flatten().map(|p| p.path.clone()).collect())
}

/// Whether library part `i` of prefab `id` lies under one of `paths`.
pub fn under(lib: &ColliderLibrary, id: u32, i: usize, paths: &[String]) -> bool {
    let Some(part) = lib.part_path(id, i) else { return false };
    paths.iter().any(|p| part == p || part.strip_prefix(p.as_str()).is_some_and(|r| r.starts_with('/')))
}

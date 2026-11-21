//! The navmesh readiness checks spawners wait on. Breadth pass: unwired (`deep_sea_nav` answers
//! NPCSpawner.WaitingForNavMesh itself).

/// A `DungeonNavmesh`'s build state.
#[derive(Debug, Clone, Copy, Default)]
pub struct DungeonNavmesh {
    pub has_build_operation_started: bool,
    /// `BuildingOperation != null`.
    pub building_operation: bool,
}

/// port: DungeonNavmesh.get_IsBuilding — only with `ai.useunitynavmesh`.
#[crate::probe::hit]
pub fn dungeon_is_building(d: &DungeonNavmesh, use_unity_navmesh: bool) -> bool {
    if use_unity_navmesh {
        if d.has_build_operation_started {
            return d.building_operation;
        }
        return true;
    }
    false
}

/// port: DungeonNavmesh.NavReady — no instance still building.
#[crate::probe::hit]
pub fn dungeon_nav_ready(instances: &[DungeonNavmesh], use_unity_navmesh: bool) -> bool {
    !instances.iter().any(|d| dungeon_is_building(d, use_unity_navmesh))
}

/// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.IsBuilt — `navmesh` = `Navmesh?.IsBuilt()`.
#[crate::probe::hit]
pub fn independant_is_built(navmesh: Option<bool>) -> bool {
    navmesh.unwrap_or(false)
}

/// port: UnityEngine.CoroutineEx.waitForSeconds — the cached `WaitForSeconds` is its duration.
#[crate::probe::hit]
pub fn wait_for_seconds(seconds: f32) -> f32 {
    seconds
}

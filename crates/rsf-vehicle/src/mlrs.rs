//! `MLRS`'s storage children (docs/server/VEHICLES.md § MLRS). The entities are the engine's.

use crate::entity::EntityEnv;

/// port: MLRS.GetRocketContainer() — `rocketStorageInstance`'s live `StorageContainer`.
pub fn rocket_container(env: &mut dyn EntityEnv, rocket_storage_uid: u64) -> Option<u64> {
    env.entity_ref(rocket_storage_uid, "StorageContainer")
}

/// port: MLRS.GetDashboardContainer() — `dashboardStorageInstance`'s live `StorageContainer`.
pub fn dashboard_container(env: &mut dyn EntityEnv, dashboard_storage_uid: u64) -> Option<u64> {
    env.entity_ref(dashboard_storage_uid, "StorageContainer")
}

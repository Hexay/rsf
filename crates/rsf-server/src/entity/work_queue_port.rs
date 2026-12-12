//! Entity work queues whose `ShouldAdd` is `base.ShouldAdd(entity) && entity.IsValid()` (the
//! `ObjectWorkQueue`/`PersistentObjectWorkQueue` base is `true`), and their `RunJob`s, which re-test
//! `ShouldAdd` before the entity's own step. Breadth pass: unwired.

use bevy_ecs::prelude::*;

use super::is_valid;

/// port: AutoTurret+UpdateAutoTurretScanQueue.ShouldAdd
/// port: AutoTurret+UpdateAutoTurretAmmoQueue.ShouldAdd
/// port: AutoTurret+UpdateAutoTurretTick.ShouldAdd
/// port: GunTrap+GunTrapScanWorkQueue.ShouldAdd
/// port: FlameTurret+UpdateFlameTurretWorkQueue.ShouldAdd
/// port: BasePlayer+LifeStoryWorkQueue.ShouldAdd
#[crate::probe::hit]
pub fn should_add(world: &World, entity: Entity) -> bool {
    is_valid(world, Some(entity))
}

/// port: AutoTurret+UpdateAutoTurretScanQueue.RunJob — `TargetScan`.
/// port: AutoTurret+UpdateAutoTurretAmmoQueue.RunJob — `UpdateTotalAmmo`.
/// port: AutoTurret+UpdateAutoTurretTick.RunJob — `RunScheduledTick`.
#[crate::probe::hit]
pub fn run_job(world: &mut World, entity: Entity, step: impl FnOnce(&mut World, Entity)) {
    if should_add(world, entity) {
        step(world, entity);
    }
}

/// port: BasePlayer+LifeStoryWorkQueue.RunJob — `UpdateTimeCategory`, without re-testing `ShouldAdd`.
#[crate::probe::hit]
pub fn life_story_run_job(world: &mut World, player: Entity, update_time_category: impl FnOnce(&mut World, Entity)) {
    update_time_category(world, player);
}

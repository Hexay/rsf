//! SpawnGroup / SpawnHandler / spawn point leaves: the respawn clock's (`tick`, `anchored`, `npc`)
//! and the ones the spawn code doesn't call yet (`spawn::spawn` holds JunkpileNPCSpawner.Spawn's chance).

use bevy_ecs::prelude::*;

use super::Live;
use super::data::Group;
use super::tick::Clock;
use crate::math::Vec3;
use crate::spawn::SpawnConvars;

/// port: SpawnHandler.PlayerScale
#[crate::probe::hit]
pub fn player_scale(c: &SpawnConvars, players: u32, scalar: f32) -> f32 {
    crate::math::mathf::max(1.0, c.player_excess(players) * scalar)
}

/// port: SpawnHandler.get_PlayerCount — `spawn.loot_population_test` when > 0.
#[crate::probe::hit]
pub fn player_count(loot_population_test: i32, active_players: usize) -> i32 {
    if loot_population_test <= 0 {
        return active_players as i32;
    }
    loot_population_test
}

/// port: SpawnGroup.WantsTimedSpawn
#[crate::probe::hit]
pub fn wants_timed_spawn(g: &Group) -> bool {
    g.respawn_max != f32::INFINITY
}

/// port: SpawnGroup.GetSpawnDelta — `player_scale` = `SpawnHandler.PlayerScale(spawn.player_scale)`.
#[crate::probe::hit]
pub fn get_spawn_delta(g: &Group, player_scale: f32) -> f32 {
    (g.respawn_max + g.respawn_min) * 0.5 / player_scale
}

/// port: SpawnGroup.GetSpawnVariance
#[crate::probe::hit]
pub fn get_spawn_variance(g: &Group, player_scale: f32) -> f32 {
    (g.respawn_max - g.respawn_min) * 0.5 / player_scale
}

/// `SpawnHandler.PlayerScale(spawn.player_scale)` at the current player count.
pub fn current_player_scale(world: &World) -> f32 {
    let c = SpawnConvars::default();
    let players = player_count(c.loot_population_test, crate::admin::active_players(world).len());
    player_scale(&c, players.max(0) as u32, c.player_scale)
}

/// A timed group's `(GetSpawnDelta, GetSpawnVariance)` at the current player scale.
pub fn spawn_delta_variance(world: &World, g: &Group) -> (f32, f32) {
    let scale = current_player_scale(world);
    (get_spawn_delta(g, scale), get_spawn_variance(g, scale))
}

/// Awake's `spawnClock.Add(GetSpawnDelta(), GetSpawnVariance(), Spawn)` of a timed group.
pub fn awake_clock(world: &mut World, g: &Group) -> Clock {
    let (delta, variance) = spawn_delta_variance(world, g);
    let now = crate::determinism::start::time(world);
    local_clock_add(world, now, delta, variance)
}

/// port: LocalClock.Add — the event's due time `Time.time + delta + Range(-variance, variance)`;
/// unpinned (rand::unpinned_range).
#[crate::probe::hit]
pub fn local_clock_add(world: &mut World, now: f32, delta: f32, variance: f32) -> Clock {
    let r = crate::rand::unpinned_range(world, "LocalClock.Add", -variance, variance);
    Clock { time: now + delta + r, delta, variance }
}

/// port: SpawnGroup.HasSpawned
#[crate::probe::hit]
pub fn has_spawned(world: &World, l: &Live, prefab_id: u32) -> bool {
    l.spawned.iter().any(|&(e, _)| {
        world.get_entity(e).is_ok() && world.get::<crate::entity::Networkable>(e).is_some_and(|n| n.prefab_id == prefab_id)
    })
}

/// port: SpawnGroup.DoesGroupContainNPCs — a prefab whose BaseCombatEntity `IsNpc`.
#[crate::probe::hit]
pub fn does_group_contain_npcs(world: &World, g: &Group) -> bool {
    let Some(prefabs) = world.get_resource::<crate::truth::Prefabs>() else { return false };
    g.prefabs.iter().filter_map(|&(id, _)| prefabs.get(id?)).any(|p| {
        // TODO(exact): BaseCombatEntity.IsNpc is per type (NPCPlayer, BaseNpc, …); ours asks the type chain
        p.is("BaseCombatEntity") && (p.is("NPCPlayer") || p.is("BaseNpc") || p.is("BaseNPC2"))
    })
}

/// port: PrefabWeight.IsActiveInEra — `server.era`.
#[crate::probe::hit]
pub fn is_active_in_era(era: i32, server_era: i32) -> bool {
    if era != 0 {
        return era == server_era;
    }
    true
}

/// port: MonumentInfo.TierToMask — `tier` is the MonumentTier bits (Tier0 1, Tier1 2, Tier2 4).
#[crate::probe::hit]
pub fn tier_to_mask(tier: i32) -> i32 {
    let mut num = 0;
    if tier & 1 != 0 {
        num |= 0x400_0000;
    }
    if tier & 2 != 0 {
        num |= 0x800_0000;
    }
    if tier & 4 != 0 {
        num |= 0x1000_0000;
    }
    num
}

/// port: DensitySpawnPopulation.GetPrefabWeight — `parameters` = `prefab.Parameters.Count`.
#[crate::probe::hit]
pub fn density_prefab_weight(parameters: Option<i32>) -> f32 {
    parameters.map_or(1.0, |count| count as f32)
}

/// port: ConvarControlledSpawnPopulationRail.GetPrefabWeight — a wagon counts
/// `TrainCar.wagons_per_engine` times; `is_wagon` None = no TrainCar (vanilla logs an error).
#[crate::probe::hit]
pub fn rail_prefab_weight(parameters: Option<i32>, is_wagon: Option<bool>, wagons_per_engine: i32) -> f32 {
    let mut num = parameters.map_or(1.0, |c| c as f32);
    if is_wagon == Some(true) {
        num *= wagons_per_engine as f32;
    }
    num
}

/// port: BaseSpawnPoint.HasPlayersIntersecting
#[crate::probe::hit]
pub fn has_players_intersecting(world: &World, position: Vec3, player_check_margin: f32) -> bool {
    crate::entity::close_connections::has_close_connections(world, position, player_check_margin)
}

/// port: SpawnPointSpawnPopulation.TryGetSpawnPoints — `BaseSpawnPoint.spawnPoints[spawnPointType]`.
#[crate::probe::hit]
pub fn try_get_spawn_points<'a>(spawn_points: &'a [(String, Vec<Vec3>)], spawn_point_type: &str) -> Option<&'a [Vec3]> {
    spawn_points.iter().find(|(t, _)| t == spawn_point_type).map(|(_, v)| v.as_slice())
}

/// port: SpawnPointSpawnPopulation.GetTargetCount
#[crate::probe::hit]
pub fn spawn_point_target_count(spawn_points: &[(String, Vec<Vec3>)], spawn_point_type: &str) -> i32 {
    try_get_spawn_points(spawn_points, spawn_point_type).map_or(0, |r| r.len() as i32)
}

/// port: ConvarControlledSpawnPointPopulation.TryGetSpawnPoints — the type's points (as
/// SpawnPointSpawnPopulation's).
#[crate::probe::hit]
pub fn convar_try_get_spawn_points<'a>(spawn_points: &'a [(String, Vec<Vec3>)], spawn_point_type: &str) -> Option<&'a [Vec3]> {
    try_get_spawn_points(spawn_points, spawn_point_type)
}

/// port: MonumentInfo.IsInBounds — `obbBounds` (position, rotation, `Bounds`).
#[crate::probe::hit]
pub fn monument_is_in_bounds(obb_bounds: &rsf_physics::vanilla::Obb, position: rsf_physics::Vec3) -> bool {
    obb_bounds.contains(position)
}

/// port: SpawnGroup.PostSpawnProcess — whether a HumanNPC gets the handler's `JungleLoadouts`:
/// a jungle biome (max type 16), outside train tunnels / labs / subs (EnvironmentManager.Check)
/// and off topology 128.
#[crate::probe::hit]
pub fn post_spawn_wants_jungle_loadout(is_human_npc: bool, biome_max_type: i32, environment_check: bool, topology_128: bool, jungle_loadouts: usize) -> bool {
    // TODO(exact): HumanNPC.EquipLoadout(JungleLoadouts) is the caller's; EnvironmentManager.Check has no volumes here
    is_human_npc && biome_max_type == 16 && !environment_check && !topology_128 && jungle_loadouts != 0
}

/// The BaseAIBrain fields NPCSpawner's stat modifiers write.
#[derive(Debug, Clone, Copy, Default)]
pub struct BrainStats {
    pub sense_range: f32,
    pub target_lost_range: f32,
    pub attack_range_multiplier: f32,
    pub listen_range: f32,
    pub check_los: bool,
    pub can_use_healing_items: bool,
}

/// port: NPCSpawner.ModifyHumanBrainStats — `spawner` holds the NPCSpawner's serialized values
/// (`TargetLostRange` multiplies); `can_use_healing_items_chance` > 0 draws once.
#[crate::probe::hit]
pub fn modify_human_brain_stats(world: &mut World, use_stat_modifiers: bool, brain: Option<&mut BrainStats>, spawner: &BrainStats, can_use_healing_items_chance: f32) {
    let Some(brain) = brain.filter(|_| use_stat_modifiers) else { return };
    brain.sense_range = spawner.sense_range;
    brain.target_lost_range *= spawner.target_lost_range;
    brain.attack_range_multiplier = spawner.attack_range_multiplier;
    brain.listen_range = spawner.listen_range;
    brain.check_los = spawner.check_los;
    if can_use_healing_items_chance > 0.0 {
        brain.can_use_healing_items = crate::rand::range(world, "NPCSpawner.ModifyHumanBrainStats", 0.0, 1.0) <= can_use_healing_items_chance;
    }
}

/// port: AIInformationZone.PointInside — `areaBox.Contains(point)`.
#[crate::probe::hit]
pub fn ai_zone_point_inside(area_box: &rsf_physics::vanilla::Obb, point: rsf_physics::Vec3) -> bool {
    area_box.contains(point)
}

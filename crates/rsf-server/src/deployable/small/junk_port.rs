//! `JunkPile`, `JunkPileWater` and `DiveSite` (JunkPile.cs, JunkPileWater.cs, DiveSite.cs): the
//! despawn timers and empty checks, the water piles' nearby-player work queue. Live sinking is
//! `populate::junkpile`. Breadth pass: unwired; engine calls are returned as [`JunkEffect`]s.

use rsf_physics::Vec3;

use crate::base::flags::RESERVED8;

/// The pile's class (the virtuals it overrides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JunkKind {
    JunkPile,
    JunkPileWater,
    DiveSite,
}

/// `SpawnGroupResetBehavior`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetBehavior {
    Default,
    Include,
    Exclude,
}

/// One of `spawngroups` as `SpawnGroupsEmpty` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnGroupView {
    pub reset_behavior: ResetBehavior,
    /// `DoesGroupContainNPCs()`.
    pub contains_npcs: bool,
    pub objects_removed: i32,
    pub current_population: i32,
    /// Per `SpawnInstances` entry: a `LootContainer` with `HasBeenLooted`.
    pub instances_looted: bool,
}

/// `JunkPile`'s server fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JunkPileState {
    pub kind: JunkKind,
    pub is_sinking: bool,
    pub time_wanting_despawn: f32,
    pub time_before_despawn: f32,
}

impl JunkPileState {
    pub fn new(kind: JunkKind) -> Self {
        Self { kind, is_sinking: false, time_wanting_despawn: 0.0, time_before_despawn: 90.0 }
    }
}

/// The invoked methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JunkInvoke {
    TimeOut,
    CheckEmpty,
    KillIfOnSleepingBag,
    EnqueueNearPlayersCheck,
    UpdateMovementFixedTick,
}

/// Engine calls, in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JunkEffect {
    Invoke { what: JunkInvoke, delay: f32 },
    InvokeRandomized { what: JunkInvoke, delay: f32, repeat: f32, random: f32 },
    CancelInvoke(JunkInvoke),
    /// `InvokeRepeatingFixedTime` when not already invoking.
    InvokeRepeatingFixedTime(JunkInvoke),
    CancelInvokeFixedTime(JunkInvoke),
    SinkAndDestroy,
    /// `spawngroups[i].Clear()` for every group.
    ClearSpawnGroups,
    Kill,
    /// `StartCoroutine(SpawnInitialCoroutine())`.
    StartSpawnInitialCoroutine,
    /// `RustNavigation.Instance.RebuildTilesUnder(this)` (only without `AI.useUnityNavmesh`).
    RebuildTilesUnder,
    /// `StabilityEntity.updateSurroundingsQueue.Add(WorldSpaceBounds().ToBounds())`.
    UpdateSurroundings,
    ToggleNetworkPositionTick(bool),
    /// `junkpileWaterWorkQueue.Add(this)`.
    EnqueueWorkQueue,
}

/// `JunkPile.DestroyIfSpawnOnSleepingBagDistance` (server var).
pub const DESTROY_IF_SPAWN_ON_SLEEPING_BAG_DISTANCE: f32 = 3.0;
/// `Vis.Entities` layer mask of `KillIfOnSleepingBag`.
pub const SLEEPING_BAG_MASK: i32 = 153_092_352;
/// `SinkAndDestroy`'s flag.
pub const SINK_FLAG: i32 = RESERVED8;

/// port: JunkPile.get_DespawnIfAnyLootTaken
/// port: DiveSite.get_DespawnIfAnyLootTaken
#[crate::probe::hit]
pub fn despawn_if_any_loot_taken(kind: JunkKind) -> bool {
    kind != JunkKind::DiveSite
}

/// port: JunkPile.TimeoutPlayerCheckRadius
/// port: DiveSite.TimeoutPlayerCheckRadius
#[crate::probe::hit]
pub fn timeout_player_check_radius(kind: JunkKind) -> f32 {
    if kind == JunkKind::DiveSite { 80.0 } else { 15.0 }
}

/// port: JunkPile.ServerInit — the base `ServerInit` is the caller's; `use_unity_navmesh` = `AI.useUnityNavmesh`.
#[crate::probe::hit]
pub fn server_init(s: &mut JunkPileState, range: impl FnMut(f32, f32) -> f32, use_unity_navmesh: bool) -> Vec<JunkEffect> {
    let mut out = start_timeout(range);
    out.push(JunkEffect::StartSpawnInitialCoroutine);
    s.is_sinking = false;
    if !use_unity_navmesh {
        out.push(JunkEffect::RebuildTilesUnder);
    }
    out
}

/// port: JunkPile.StartTimeout — `range` = `Random.Range(float,float)`.
#[crate::probe::hit]
pub fn start_timeout(mut range: impl FnMut(f32, f32) -> f32) -> Vec<JunkEffect> {
    let delay = (1800.0f64 + f64::from(range(-30.0, 30.0))) as f32;
    vec![
        JunkEffect::Invoke { what: JunkInvoke::TimeOut, delay },
        JunkEffect::InvokeRandomized { what: JunkInvoke::CheckEmpty, delay: 10.0, repeat: 30.0, random: 5.0 },
    ]
}

/// port: JunkPile.KillIfOnSleepingBag — `bags` = the `Vis.Entities` sleeping-bag count within
/// [`DESTROY_IF_SPAWN_ON_SLEEPING_BAG_DISTANCE`] on [`SLEEPING_BAG_MASK`].
#[crate::probe::hit]
pub fn kill_if_on_sleeping_bag(bags: usize) -> Vec<JunkEffect> {
    if bags > 0 { vec![JunkEffect::ClearSpawnGroups, JunkEffect::Kill] } else { Vec::new() }
}

/// port: JunkPile.DoServerDestroy — after the base's.
#[crate::probe::hit]
pub fn do_server_destroy(use_unity_navmesh: bool) -> Vec<JunkEffect> {
    let mut out = vec![JunkEffect::UpdateSurroundings];
    if !use_unity_navmesh {
        out.push(JunkEffect::RebuildTilesUnder);
    }
    out
}

/// port: JunkPile.SpawnGroupsEmpty — `npc_population` = `NPCSpawn?.currentPopulation`.
#[crate::probe::hit]
pub fn spawn_groups_empty(kind: JunkKind, groups: &[SpawnGroupView], npc_population: Option<i32>) -> bool {
    let any_loot = despawn_if_any_loot_taken(kind);
    for g in groups {
        if g.reset_behavior == ResetBehavior::Exclude || (g.contains_npcs && g.reset_behavior != ResetBehavior::Include) {
            continue;
        }
        if any_loot {
            if g.objects_removed > 0 || g.instances_looted {
                return true;
            }
        } else if g.current_population > 0 {
            return false;
        }
    }
    if npc_population.is_some_and(|p| p > 0) {
        return false;
    }
    !any_loot
}

/// port: JunkPile.CheckEmpty — `has_close` = `BaseNetworkable.HasCloseConnections(position, radius)`.
#[crate::probe::hit]
pub fn check_empty(
    s: &mut JunkPileState,
    groups: &[SpawnGroupView],
    npc_population: Option<i32>,
    has_close: impl Fn(f32) -> bool,
) -> Vec<JunkEffect> {
    if spawn_groups_empty(s.kind, groups, npc_population) && !has_close(timeout_player_check_radius(s.kind)) {
        s.time_wanting_despawn = (f64::from(s.time_wanting_despawn) + 30.0) as f32;
        if s.time_wanting_despawn >= s.time_before_despawn {
            return vec![JunkEffect::CancelInvoke(JunkInvoke::CheckEmpty), JunkEffect::SinkAndDestroy];
        }
    } else {
        s.time_wanting_despawn = 0.0;
    }
    Vec::new()
}

/// port: JunkPile.TimeOut — the result-less `SpawnGroupsEmpty()` call has no effect.
#[crate::probe::hit]
pub fn time_out(kind: JunkKind, has_close: impl Fn(f32) -> bool) -> Vec<JunkEffect> {
    if has_close(timeout_player_check_radius(kind)) {
        return vec![JunkEffect::Invoke { what: JunkInvoke::TimeOut, delay: 30.0 }];
    }
    vec![JunkEffect::SinkAndDestroy]
}

/// A yield of `SpawnInitialCoroutine`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CoroutineYield {
    None,
    WaitForSeconds(f32),
    WaitForEndOfFrame,
}

/// The compiler's `<SpawnInitialCoroutine>d__N` state machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnInitialCoroutine {
    state: i32,
    index: usize,
    groups: usize,
    current: CoroutineYield,
}

/// port: JunkPile.SpawnInitialCoroutine — `groups` = `spawngroups.Length`.
#[crate::probe::hit]
pub fn spawn_initial_coroutine(groups: usize) -> SpawnInitialCoroutine {
    SpawnInitialCoroutine { state: 0, index: 0, groups, current: CoroutineYield::None }
}

impl SpawnInitialCoroutine {
    /// `MoveNext`: wait 1 s, then per group an end-of-frame wait before its `SpawnInitial()`.
    pub fn move_next(&mut self, mut spawn_initial: impl FnMut(usize)) -> bool {
        match self.state {
            0 => {
                self.current = CoroutineYield::WaitForSeconds(1.0);
                self.state = 1;
                return true;
            }
            1 => {}
            2 => {
                spawn_initial(self.index);
                self.index += 1;
            }
            _ => return false,
        }
        if self.index < self.groups {
            self.current = CoroutineYield::WaitForEndOfFrame;
            self.state = 2;
            return true;
        }
        self.state = -1;
        false
    }

    /// The coroutine's `IEnumerator.Current`.
    pub fn current(&self) -> CoroutineYield {
        self.current
    }
}

/// `JunkPileWater`'s server fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JunkPileWaterState {
    pub update_cull_range: f32,
    pub has_players_nearby: bool,
    /// `TimeUntil nextPlayerCheck`'s target `Time.time`.
    pub next_player_check: f32,
    /// `IsInvokingFixedTime(updateMovementFixedTick)`.
    pub fixed_tick_running: bool,
}

impl Default for JunkPileWaterState {
    fn default() -> Self {
        Self { update_cull_range: 16.0, has_players_nearby: false, next_player_check: 0.0, fixed_tick_running: false }
    }
}

/// port: JunkPileWater.get_Entity — the pile itself.
#[crate::probe::hit]
pub fn entity<T>(this: T) -> T {
    this
}

/// port: JunkPileWater.ServerInit — after `JunkPile.ServerInit`.
#[crate::probe::hit]
pub fn water_server_init() -> JunkEffect {
    JunkEffect::InvokeRandomized { what: JunkInvoke::EnqueueNearPlayersCheck, delay: 0.0, repeat: 0.75, random: 0.25 }
}

/// port: JunkPileWater.EnqueueNearPlayersCheck
#[crate::probe::hit]
pub fn enqueue_near_players_check() -> JunkEffect {
    JunkEffect::EnqueueWorkQueue
}

/// port: JunkPileWater+JunkpileWaterWorkQueue.ShouldAdd — `base.ShouldAdd` (non-null) and `IsValid()`.
#[crate::probe::hit]
pub fn work_queue_should_add(present: bool, is_valid: bool) -> bool {
    present && is_valid
}

/// port: JunkPileWater+JunkpileWaterWorkQueue.RunJob
#[crate::probe::hit]
pub fn work_queue_run_job(
    s: &mut JunkPileWaterState,
    present: bool,
    is_valid: bool,
    now: f32,
    range: impl FnMut(f32, f32) -> f32,
    has_close: impl Fn(f32) -> bool,
) -> Vec<JunkEffect> {
    if work_queue_should_add(present, is_valid) { update_nearby_players(s, now, range, has_close) } else { Vec::new() }
}

/// port: JunkPileWater.UpdateNearbyPlayers — `now` = `Time.time`; `has_close` as [`check_empty`].
#[crate::probe::hit]
pub fn update_nearby_players(
    s: &mut JunkPileWaterState,
    now: f32,
    mut range: impl FnMut(f32, f32) -> f32,
    has_close: impl Fn(f32) -> bool,
) -> Vec<JunkEffect> {
    if s.next_player_check - now > 0.0 {
        return Vec::new();
    }
    let wait = range(0.5, 1.0);
    s.next_player_check = (f64::from(now) + f64::from(wait)) as f32;
    s.has_players_nearby = has_close(s.update_cull_range);
    let mut out = vec![JunkEffect::ToggleNetworkPositionTick(s.has_players_nearby)];
    if s.has_players_nearby {
        if !s.fixed_tick_running {
            s.fixed_tick_running = true;
            out.push(JunkEffect::InvokeRepeatingFixedTime(JunkInvoke::UpdateMovementFixedTick));
        }
    } else {
        s.fixed_tick_running = false;
        out.push(JunkEffect::CancelInvokeFixedTime(JunkInvoke::UpdateMovementFixedTick));
    }
    out
}

/// port: JunkPileWater.KillIfInMonument — `topology` = `TopologyMap.GetTopology(position)` (None:
/// no map), `has_path` = `TerrainMeta.Path != null`; 0x400 = `TerrainTopology.MONUMENT`.
#[crate::probe::hit]
pub fn kill_if_in_monument(topology: Option<i32>, has_path: bool) -> Option<JunkEffect> {
    (topology.is_some_and(|t| t & 0x400 != 0) && has_path).then_some(JunkEffect::Kill)
}

/// port: DiveSite.Spawn — after the base `Spawn`: `vehicle_near` = `Physics.CheckSphere(pos.WithY(0), 5,
/// 134217728)`, `station_overlap` = `BoatBuildingStation.GetStationIntersectingOBB(..) != null`.
#[crate::probe::hit]
pub fn dive_site_spawn(_pos: Vec3, vehicle_near: bool, station_overlap: bool) -> Option<JunkEffect> {
    (vehicle_near || station_overlap).then_some(JunkEffect::Kill)
}

/// `DiveSiteBuoy`'s fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiveSiteBuoy {
    pub update_cull_range: f32,
    pub rotation_rate: Vec3,
    pub initial_spawn_range: f32,
    /// `IsInvoking(updateAction)`.
    pub updating: bool,
}

/// The buoy's invokes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuoyEffect {
    UpdateMovement,
    InvokeRandomizedCheck { delay: f32, repeat: f32, random: f32 },
    /// `InvokeRepeating(updateAction, 0, 0)`: every frame.
    InvokeRepeatingUpdate,
    CancelUpdate,
    ToggleNetworkPositionTick(bool),
}

/// port: DiveSiteBuoy.get_updateAction — `UpdateMovement`.
#[crate::probe::hit]
pub fn buoy_update_action() -> BuoyEffect {
    BuoyEffect::UpdateMovement
}

/// port: DiveSiteBuoy.ServerInit — after the base's; `has_close` as [`check_empty`].
#[crate::probe::hit]
pub fn buoy_server_init(b: &DiveSiteBuoy, has_close: impl Fn(f32) -> bool) -> Vec<BuoyEffect> {
    let mut out = Vec::new();
    if !has_close(b.initial_spawn_range) {
        out.push(BuoyEffect::UpdateMovement);
    }
    out.push(BuoyEffect::InvokeRandomizedCheck { delay: 0.0, repeat: 10.0, random: 5.0 });
    out
}

/// port: DiveSiteBuoy.CheckForNearbyPlayers
#[crate::probe::hit]
pub fn buoy_check_for_nearby_players(b: &mut DiveSiteBuoy, has_close: impl Fn(f32) -> bool) -> Vec<BuoyEffect> {
    let near = has_close(b.update_cull_range);
    let mut out = Vec::new();
    if near && !b.updating {
        b.updating = true;
        out.push(BuoyEffect::InvokeRepeatingUpdate);
    } else if !near && b.updating {
        b.updating = false;
        out.push(BuoyEffect::CancelUpdate);
    }
    out.push(BuoyEffect::ToggleNetworkPositionTick(near));
    out
}

/// port: DiveSiteBuoy.UpdateMovement — `surface` = `WaterLevel.GetWaterSurface(pos, waves, no
/// volumes)`; bobs 0.075 m at 3 rad/s and spins by `RotationRate·dt` (degrees).
#[crate::probe::hit]
pub fn buoy_update_movement(b: &DiveSiteBuoy, pos: Vec3, rot: rsf_physics::Quat, surface: f32, time: f32, dt: f32) -> (Vec3, rsf_physics::Quat) {
    use crate::math::{mathf, unity};
    let mut p = pos;
    let s = mathf::sin((f64::from(time) * 3.0) as f32);
    p.y = (f64::from(surface) + f64::from(s) * 0.075) as f32;
    let r = unity::mul(rot, unity::euler(unity::scale_v(b.rotation_rate, dt)));
    (p, r)
}

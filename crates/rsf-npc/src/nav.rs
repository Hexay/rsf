//! What the state bodies ask the engine beyond [`Host`]: the owner's `BaseNavigator`,
//! `HumanPathFinder`, `AIInformationZone` points and `HumanNPC` actions. Points (`AIMovePoint`,
//! `AICoverPoint`) and zones are host handles.

use rsf_ai::math::V3;

use crate::host::Host;

/// `BaseNavigator.NavigationSpeed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Slowest,
    Slow,
    Normal,
    Fast,
}

/// The navigator's prefab tuning the states read.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NavParams {
    pub face_target_chase_distance: f32,
    pub best_movement_point_max_distance: f32,
    pub can_path_find_to_chase_target_if_no_move_point: bool,
    pub path_find_chase_los_distance_multiplier: f32,
    pub path_find_chase_los_attempt_count: i32,
    pub can_use_random_move_point_if_non_found: bool,
    pub max_roam_distance_from_home: f32,
    pub best_roam_point_max_distance: f32,
    pub best_cover_point_max_distance: f32,
    pub face_move_towards_target: bool,
    pub move_towards_speed: Speed,
}

impl Default for Speed {
    fn default() -> Self {
        Speed::Normal
    }
}

/// `GetBestMovePointNear`'s mode flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MovePointQuery {
    pub return_closest: bool,
    pub return_random: bool,
}

pub trait Nav {
    fn nav_params(&self) -> NavParams;
    /// `BaseNavigator.SetDestination(pos, speed, updateInterval)`.
    fn set_destination(&mut self, pos: V3, speed: Speed, update_interval: f32) -> bool;
    fn stop(&mut self);
    fn moving(&mut self) -> bool;
    fn set_current_speed(&mut self, speed: Speed);
    fn set_facing_entity(&mut self, id: u64);
    fn set_facing_direction(&mut self, dir: V3);
    fn clear_facing_override(&mut self);
    fn set_braking(&mut self, on: bool);

    /// `HumanPathFinder.GetRandomPositionAround(position, minDistFrom, maxDistFrom)`.
    fn random_position_around(&mut self, center: V3, min: f32, max: f32) -> V3;
    /// `HumanPathFinder.GetBestRoamPoint`.
    fn best_roam_point(&mut self, anchor: V3, pos: V3, fwd: V3, max_home: f32, max_dist: f32) -> Option<u64>;
    /// `HumanNPC.GetInformationZone(pos)`.
    fn information_zone(&mut self, pos: V3) -> Option<u64>;
    /// `AIInformationZone.GetBestMovePointNear(target, from=owner, 0, maxRange, checkLOS, owner, …)`.
    fn best_move_point_near(&mut self, zone: u64, target: u64, max_range: f32, q: MovePointQuery) -> Option<u64>;
    /// `AIInformationZone.GetBestCoverPoint(pos, hideFrom, min, max, owner)`.
    fn best_cover_point(&mut self, zone: u64, pos: V3, hide_from: V3, min: f32, max: f32) -> Option<u64>;
    fn point_position(&mut self, point: u64) -> V3;
    fn point_radius(&mut self, point: u64) -> f32;
    /// `AIPoint.SetUsedBy(owner, duration)`; None = the one-arg overload (no `ClearUsed` invoke).
    fn set_used_by(&mut self, point: u64, duration: Option<f32>);
    fn clear_if_used_by(&mut self, point: u64);

    /// `BaseNavigator.Path` (an `AIMovePointPath` handle).
    fn nav_path(&mut self) -> Option<u64>;
    /// `AIInformationZone.GetForPoint(pos)` (falls back to the nearest zone).
    fn zone_for_point(&mut self, pos: V3) -> Option<u64>;
    fn zone_nearest_path(&mut self, zone: u64, pos: V3) -> Option<u64>;
    /// `AIMovePointPath.FindNearestPointIndex` / `FindNearestPoint`.
    fn path_nearest_index(&mut self, path: u64, pos: V3) -> i32;
    fn path_nearest_point(&mut self, path: u64, pos: V3) -> Option<u64>;
    /// `GetNextPointIndex(index, ref direction)`; `dir` = `PathDirection` as int.
    fn path_next_index(&mut self, path: u64, index: i32, dir: &mut i32) -> i32;
    fn path_point_at(&mut self, path: u64, index: i32) -> Option<u64>;
    /// `AIMovePoint.HasLookAtPoints` / `GetRandomLookAtPoint` (its position) / `WaitTime`.
    fn point_has_look_at_points(&mut self, point: u64) -> bool;
    fn point_random_look_at(&mut self, point: u64) -> Option<V3>;
    fn point_wait_time(&mut self, point: u64) -> f32;

    /// `HumanNPC` actions.
    fn set_ducked(&mut self, on: bool);
    fn start_gesture(&mut self, id: u32);
    fn cancel_gesture(&mut self);
    fn ammo_fraction_remaining(&mut self) -> f32;
    fn attempt_reload(&mut self);
    /// `FindHealingItem` → `UseHealingItem` when the cover check passes; false: none held.
    fn has_healing_item(&mut self) -> bool;
    fn use_healing_item(&mut self);
    fn health_fraction(&mut self) -> f32;
    fn eyes_body_forward(&mut self) -> V3;
    fn last_attacked_dir(&mut self) -> V3;
    fn seconds_since_attacked(&mut self) -> f32;
    fn kill(&mut self);
    /// `ScientistBrain.OnStateChanged`'s `PlayerFlags.Relaxed`.
    fn set_relaxed(&mut self, on: bool);
    /// `Physics.Linecast(a, b, mask, Ignore)`.
    fn linecast(&mut self, a: V3, b: V3, mask: i32) -> bool;
}

/// The bodies' host: both halves.
pub trait Npc: Host + Nav {}

impl<T: Host + Nav> Npc for T {}

//! What the state bodies ask the engine beyond [`Host`]: the owner's `BaseNavigator`,
//! `HumanPathFinder`, `AIInformationZone` points and `HumanNPC` actions. Points (`AIMovePoint`,
//! `AICoverPoint`) and zones are host handles.

use rsf_ai::math::V3;

use crate::host::Host;

/// `BaseNavigator.NavigationSpeed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Speed {
    Slowest,
    Slow,
    #[default]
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
    fn set_ducked(&mut self, on: bool) {
        crate::human::set_ducked(self, on)
    }
    /// `modelState.ducked = flag` / `BaseEntity.SendNetworkUpdate` (for [`crate::human::set_ducked`]).
    fn set_model_state_ducked(&mut self, _flag: bool) {
        unimplemented!("modelState.ducked: not wired")
    }
    fn send_network_update(&mut self) {
        unimplemented!("SendNetworkUpdate: not wired")
    }
    fn start_gesture(&mut self, id: u32);
    fn cancel_gesture(&mut self);
    fn ammo_fraction_remaining(&mut self) -> f32 {
        crate::human::ammo_fraction_remaining(self)
    }
    /// `GetAttackEntity()?.AmmoFraction()` (None: no attack entity).
    fn attack_entity_ammo_fraction(&mut self) -> Option<f32> {
        unimplemented!("AttackEntity.AmmoFraction: not wired")
    }
    fn attempt_reload(&mut self);
    /// `FindHealingItem` → `UseHealingItem` when the cover check passes; false: none held.
    fn has_healing_item(&mut self) -> bool;
    fn use_healing_item(&mut self);
    fn health_fraction(&mut self) -> f32;
    fn eyes_body_forward(&mut self) -> V3;
    fn last_attacked_dir(&mut self) -> V3;
    fn seconds_since_attacked(&mut self) -> f32;
    fn kill(&mut self);
    /// `MountAPC`: `Entity[7]`'s `OnScientistMounted` (a BradleyAPC), then `Kill()`.
    fn mount_apc(&mut self, _apc: Option<u64>) {
        self.kill()
    }
    /// `ScientistBrain.OnStateChanged`'s `PlayerFlags.Relaxed`.
    fn set_relaxed(&mut self, on: bool);
    /// `Physics.Linecast(a, b, mask, Ignore)`.
    fn linecast(&mut self, a: V3, b: V3, mask: i32) -> bool;
}

/// What ScarecrowBrain and BaseFleeState add: roam/flee positions, stopping distance, the
/// scarecrow's attack side and beancans.
pub trait FleeNav {
    /// `BasePathFinder.GetBestRoamPosition` / `GetBestRoamPositionFromAnchor`.
    fn best_roam_position(&mut self, anchor: V3, fallback: V3, min: f32, max: f32, from_anchor: bool) -> V3;
    /// `BasePathFinder.GetBestFleePosition(nav, senses, from, fallback, min, max, out result)`.
    fn best_flee_position(&mut self, from: u64, fallback: V3, min: f32, max: f32) -> Option<V3>;
    /// `BaseNavigator.UpdateIntervalElapsed`.
    fn update_interval_elapsed(&mut self, interval: f32) -> bool;
    /// `BaseNavigator.StoppingDistance`; the setter writes the agent's too.
    fn stopping_distance(&mut self) -> f32;
    fn set_stopping_distance(&mut self, d: f32);

    /// `ScarecrowNPC`: `Flags.Reserved3` (a `FlagsUpdateScope`, network update).
    fn set_reserved3(&mut self, on: bool);
    /// `IAIAttack.CanAttack` / `StartAttacking` / `StopAttacking`.
    fn can_attack(&mut self, target: u64) -> bool;
    fn start_attacking(&mut self, target: u64);
    fn stop_attacking(&mut self);
    /// `AI.npc_use_thrown_weapons && Halloween.scarecrows_throw_beancans && Time.time >=
    /// ScarecrowNPC.NextBeanCanAllowedTime`.
    fn beancans_allowed(&mut self) -> bool;
    /// `NPCPlayer.TryUseThrownWeapon(target, attackRate)`.
    fn try_use_thrown_weapon(&mut self, target: u64, attack_rate: f32) -> bool;
    /// `modelState.aiming`.
    fn aiming(&mut self) -> bool;
    /// `ScarecrowNPC.RoamAroundHomePoint`.
    fn roam_around_home_point(&mut self) -> bool;
}

/// The bodies' host: both halves.
pub trait Npc: Host + Nav + FleeNav {}

impl<T: Host + Nav + FleeNav> Npc for T {}

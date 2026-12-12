//! What the `LivestockAnimalFSM` bodies read or do beyond [`AnimalEnv`]: the owner
//! `LivestockAnimal` (members by vanilla name), other entities, its agent and senses
//! ([`LivestockFsmEnv`]), and the generic base states' bodies ([`BaseStateEnv`]).

use crate::animal::chase::{Flee, MoveToTarget};
use crate::animal::env::{AnimalEnv, Gait};
use crate::fsm::Status;
use crate::livestock::DayActivity;
use crate::livestock::footprint::Footprint;
use crate::math::V3;
use crate::montage::Clip;

/// The `HitInfo` fields the FSM reads; `None` where vanilla passes a null `HitInfo`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hit {
    pub attack_normal: V3,
    /// `damageTypes.Total()`.
    pub damage_total: f32,
}

/// A `GetBrainsInSphere<LivestockAnimal>` result as `Trans_CanBreed` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MateView {
    pub id: u64,
    /// `transform.position`; None = null or destroyed (`Eqs.NearestBeyond` skips it).
    pub position: Option<V3>,
    pub herd_mate: bool,
    pub can_be_pregnant: bool,
    pub leading: bool,
    pub happy: bool,
    /// Its FSM's `MateSuitor.Get(true)`; None = no `LivestockAnimalFSM`.
    pub suitor: Option<Option<u64>>,
}

pub trait LivestockFsmEnv: AnimalEnv {
    /// `TOD_Sky.Instance.IsNight`.
    fn is_night(&mut self) -> bool;
    fn own_id(&mut self) -> u64;

    /// `Livestock.*` convars.
    fn breeding_enabled(&mut self) -> bool;
    fn breed_search_radius(&mut self) -> f32;
    fn grudge_range(&mut self) -> f32;
    fn max_trust(&mut self) -> f32;
    fn trust_to_lead(&mut self) -> f32;
    fn trust_to_tolerate(&mut self) -> f32;

    fn is_dead(&mut self) -> bool;
    fn is_infant(&mut self) -> bool;
    fn is_adult(&mut self) -> bool;
    fn is_male(&mut self) -> bool;
    fn is_leading(&mut self) -> bool;
    fn is_sleeping(&mut self) -> bool;
    fn is_lying_down(&mut self) -> bool;
    fn is_off_its_feet(&mut self) -> bool;
    fn is_settling_down(&mut self) -> bool;
    fn is_head_down(&mut self) -> bool;
    fn is_grazing(&mut self) -> bool;
    fn is_pregnant(&mut self) -> bool;
    fn is_calving(&mut self) -> bool;
    fn is_finding_its_feet(&mut self) -> bool;
    fn is_happy(&mut self) -> bool;
    fn is_very_happy(&mut self) -> bool;
    fn is_starving(&mut self) -> bool;
    fn is_dependent(&mut self) -> bool;
    fn is_protective_of_calf(&mut self) -> bool;
    fn is_grazing_from_trough(&mut self) -> bool;
    fn has_trough_food_left(&mut self) -> bool;
    fn can_breed(&mut self) -> bool;
    fn needs_food(&mut self) -> bool;
    fn needs_water(&mut self) -> bool;
    /// `Fullness.NeedValue`.
    fn fullness(&mut self) -> f32;
    fn trough_fullness_ceiling(&mut self) -> f32;
    fn consume_search_radius(&mut self) -> f32;
    fn age_rest_duration_scale(&mut self) -> f32;
    fn sleep_offset(&mut self) -> f32;
    fn health_fraction(&mut self) -> f32;
    /// `BaseCombatEntity.lastAttackedTime`.
    fn last_attacked_time(&mut self) -> f32;
    fn recently_heard_loud_noise(&mut self) -> bool;
    fn heard_loud_noise_within(&mut self, range: f32) -> bool;
    fn herd_mate_recently_hurt(&mut self) -> bool;
    fn home_position(&mut self) -> V3;

    /// `LeadingPlayer.Get(true)`.
    fn leading_player(&mut self) -> Option<u64>;
    /// `CuriousAbout` (the getter: `null` unless `WouldFollowOutOfCuriosity`).
    fn curious_about(&mut self) -> Option<u64>;
    /// `StartCuriousFollow`: `curiousAbout = NearbyTrustedPlayer`, returned.
    fn start_curious_follow(&mut self) -> Option<u64>;
    fn stop_curious_follow(&mut self);
    /// `CountWalkingAbreast(player, out onLeft, out onRight)`.
    fn count_walking_abreast(&mut self, player: u64) -> (i32, i32);
    fn acts_curious(&mut self) -> bool;
    fn nearby_trusted_player(&mut self) -> Option<u64>;
    fn would_follow_out_of_curiosity(&mut self, player: Option<u64>) -> bool;
    fn is_pulled_away_by(&mut self, player: u64) -> bool;
    fn estimated_speed_2d(&mut self, player: u64) -> f32;
    /// `TryGetRememberedAggressor`.
    fn remembered_aggressor(&mut self) -> Option<u64>;
    fn is_sore_at(&mut self, id: u64) -> bool;
    fn trust_of(&mut self, player: u64) -> f32;
    fn has_protective_mother_nearby(&mut self) -> bool;
    fn has_dependents_nearby(&mut self) -> bool;
    fn find_nearest_dependent(&mut self, position: V3, within: f32) -> Option<u64>;
    fn find_herd_to_return_to(&mut self) -> Option<u64>;
    /// `MotherAnimal`.
    fn mother(&mut self) -> Option<u64>;
    /// `MotherAnimal.GetComponent<RustNavMeshAgent>().nextPosition`.
    fn mother_next_position(&mut self, mother: u64) -> V3;
    fn try_get_herd_flee_heading(&mut self) -> Option<V3>;
    fn try_get_herd_centroid(&mut self) -> Option<V3>;
    fn gather_resting_footprints(&mut self, around: V3) -> Vec<Footprint>;
    fn resting_footprint_for(&mut self, destination: V3, stopping_distance: f32) -> Footprint;
    fn find_food_troughs(&mut self) -> Vec<u64>;
    fn find_drink_barrels(&mut self) -> Vec<u64>;
    fn is_drinkable_shore(&mut self, p: V3) -> bool;
    /// `source is HitchTrough && CanEatFrom(trough, out _)`.
    fn can_eat_from(&mut self, source: u64) -> bool;
    fn is_hitch_trough(&mut self, id: u64) -> bool;
    /// `source is LiquidContainer && CanDrinkFrom(container)`.
    fn can_drink_from(&mut self, source: u64) -> bool;
    /// `if (source is LiquidContainer c) ConsumeFromBarrel(c)`.
    fn consume_from_barrel(&mut self, source: u64);

    fn set_resting(&mut self, on: bool);
    fn set_sleeping(&mut self, on: bool);
    fn set_lying_in(&mut self, on: bool);
    fn set_grazing(&mut self, on: bool);
    fn set_drinking(&mut self, on: bool);
    fn set_frisky(&mut self, on: bool);
    fn set_grazing_from_trough(&mut self, trough: Option<u64>);
    fn record_helping_source(&mut self, from_trough: bool);
    fn mark_on_its_feet(&mut self);
    fn clear_spook(&mut self);
    fn take_startle(&mut self) -> bool;
    fn clear_herd_distress(&mut self);
    fn publish_herd_flee_heading(&mut self, heading: V3);
    fn tick_day_budget(&mut self, activity: DayActivity, dt: f32);
    /// `LivestockCensus.RecordDeath(hit, transform.position)`.
    fn record_death(&mut self, hit: Option<&Hit>);

    /// `EntityRef.Get(true) != null`.
    fn entity_exists(&mut self, id: u64) -> bool;
    fn entity_position(&mut self, id: u64) -> V3;
    fn entity_is_dead(&mut self, id: u64) -> bool;
    fn parent_entity(&mut self, id: u64) -> Option<u64>;
    fn center_point(&mut self, id: u64) -> V3;
    fn is_player(&mut self, id: u64) -> bool;
    fn is_combat_entity(&mut self, id: u64) -> bool;
    /// `Owner.transform.right`.
    fn right(&mut self) -> V3;
    /// `ToNonNpcPlayer(out _)`.
    fn is_non_npc_player(&mut self, id: u64) -> bool;
    /// `player == null || IsDead() || IsNpc`.
    fn player_dead_or_npc(&mut self, id: u64) -> bool;
    fn in_safe_zone(&mut self, id: u64) -> bool;
    fn own_in_safe_zone(&mut self) -> bool;
    /// `Trans_IsTargetProtectedByMount.IsProtected`.
    fn is_protected_by_mount(&mut self, id: u64) -> bool;
    /// `Owner.ClosestPoint(p)`.
    fn closest_point(&mut self, p: V3) -> V3;
    fn players_in_sphere(&mut self, centre: V3, radius: f32) -> Vec<u64>;
    fn mates_in_sphere(&mut self, centre: V3, radius: f32) -> Vec<MateView>;
    /// `WaterLevel.GetWaterDepth(p, false, false)`.
    fn water_depth_plain(&mut self, p: V3) -> f32;
    /// `GamePhysics.CheckSphere(Server, p, radius, mask, Ignore)`.
    fn check_sphere(&mut self, p: V3, radius: f32, mask: i32) -> bool;
    /// `GamePhysics.LineOfSight(a, b, mask, ignore)`.
    fn line_of_sight(&mut self, a: V3, b: V3, mask: i32, ignore: u64) -> bool;
    fn is_overgrazed(&mut self, p: V3) -> bool;
    fn register_graze(&mut self, p: V3);
    fn on_attacked(&mut self, target: u64, damage: f32, damage_type: i32);
    fn do_push(&mut self, player: u64, v: V3);

    /// `Senses.TrySetTarget`.
    fn try_set_target(&mut self, id: u64);
    /// `Senses.GetVisibilityStatus(id, out s) && s.isInWaterCached`.
    fn target_in_water_cached(&mut self, id: u64) -> bool;

    /// `MateSuitor`'s FSM: `CurrentState == frolic`.
    fn is_frolicking(&mut self, id: u64) -> bool;
    /// `Agent.IsNavMeshBuilt` / `Agent.isOnNavMesh`.
    fn agent_navmesh_built(&mut self) -> bool;
    fn agent_on_navmesh(&mut self) -> bool;
    fn agent_velocity_magnitude(&mut self) -> f32;
    fn agent_jog_speed(&mut self) -> f32;
    fn agent_stopping_distance(&mut self) -> f32;
    fn agent_destination(&mut self) -> V3;
    fn agent_emergency_deceleration(&mut self) -> f32;
    /// `Agent.GetSpeedForGait(Agent.PenalisedGait(gait))`.
    fn agent_penalised_gait_speed(&mut self, gait: Gait) -> f32;
    /// `Agent.Raycast(startNS, endNS, out hitNS)`: the hit's position (nav space), None = no hit.
    fn agent_raycast(&mut self, start: V3, end: V3) -> Option<V3>;
    /// `Agent.CanReach(p)` (world space).
    fn agent_can_reach(&mut self, p: V3) -> bool;
    fn world_to_nav(&mut self, p: V3) -> V3;
    fn nav_to_world(&mut self, p: V3) -> V3;
    fn is_at_topology(&mut self, p: V3, topology: i32) -> bool;
    fn is_splat(&mut self, p: V3, splats: i32) -> bool;
    fn is_biome(&mut self, p: V3, biomes: i32) -> bool;
}

/// The generic base states' bodies the livestock overrides call into (`base.*`).
pub trait BaseStateEnv {
    /// `State_MoveToTarget.OnStateEnter/Update/Exit`; `dest` = the override's `GetMoveDestination`.
    fn move_to_target_enter(&mut self, m: &MoveToTarget, dest: &mut dyn FnMut(&mut Self) -> Option<V3>) -> Status;
    fn move_to_target_update(&mut self, m: &MoveToTarget, dest: &mut dyn FnMut(&mut Self) -> Option<V3>) -> Status;
    fn move_to_target_exit(&mut self, m: &MoveToTarget);
    fn flee_enter(&mut self, flee: &mut Flee) -> Status;
    fn flee_update(&mut self, flee: &mut Flee, dt: f32) -> Status;
    fn flee_exit(&mut self, flee: &mut Flee);
    /// `State_Flee.MoveAwayFromTarget`.
    fn flee_move_away_from_target(&mut self, flee: &mut Flee) -> Status;
    /// `State_Flee.GetFleeDirection`.
    fn flee_direction(&mut self, flee: &mut Flee, pos_ns: V3, target: V3) -> V3;
    /// `State_PlayAnimation.OnStateEnter/Update` with `Animation` = `clip`.
    fn play_animation_enter(&mut self, clip: Option<&Clip>) -> Status;
    fn play_animation_update(&mut self, dt: f32) -> Status;
    /// `State_PlayAnimationRM.OnStateEnter` with `Animation` = `clip`.
    fn play_animation_rm_enter(&mut self, clip: Option<&Clip>) -> Status;
    /// `State_Hurt.ShouldStagger(owner, hit)`.
    fn hurt_should_stagger(&mut self, hit: Option<&Hit>) -> bool;
    /// `GetComponent<RootMotionPlayer>().PlayServerAdditive(clip)`.
    fn play_server_additive(&mut self, clip: &Clip);
}

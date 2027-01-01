//! `LivestockFsmEnv` for the livestock host: the owner's members (env_owner.rs), other entities,
//! terrain and the agent (env_world.rs). A leaf ours can't answer yet returns vanilla's
//! no-op/false and is recorded (`Ls::na`): trace.rs lists the ones a window reaches.

use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::livestock::footprint::Footprint;
use rsf_ai::livestock::{DayActivity, LivestockEnv, flags};
use rsf_ai::livestock_fsm::{Hit, LivestockFsmEnv, MateView};
use rsf_ai::math::V3;

use super::env_owner::combat_dead;
use super::host::Ls;
use crate::livestock::feed;

/// One `fn name(&mut self, args) -> T { body }` per line.
macro_rules! leaves {
    ($s:ident; $(fn $n:ident($($a:ident: $t:ty),*) -> $r:ty = $body:expr;)*) => {
        $(fn $n(&mut $s $(, $a: $t)*) -> $r { $body })*
    };
}

impl LivestockFsmEnv for Ls {
    leaves! { self;
        fn is_night() -> bool = crate::metabolism::sun::is_night(self.world());
        fn own_id() -> u64 = self.id;
        fn breeding_enabled() -> bool = self.cv().breeding_enabled;
        fn breed_search_radius() -> f32 = self.cv().breed_search_radius;
        fn grudge_range() -> f32 = self.cv().grudge_range;
        fn max_trust() -> f32 = self.cv().max_trust;
        fn trust_to_lead() -> f32 = self.cv().trust_to_lead;
        fn trust_to_tolerate() -> f32 = self.cv().trust_to_tolerate;
        fn is_dead() -> bool = combat_dead(self.world(), self.id);
        fn is_infant() -> bool = Ls::is_infant(self);
        fn is_adult() -> bool = self.own.is_adult();
        fn is_male() -> bool = self.own.is_male;
        fn is_leading() -> bool = Ls::is_leading(self);
        fn is_sleeping() -> bool = self.has(flags::SLEEPING);
        fn is_lying_down() -> bool = Ls::is_lying_down(self);
        fn is_off_its_feet() -> bool = Ls::is_off_its_feet(self);
        fn is_settling_down() -> bool = Ls::is_settling_down(self);
        fn is_head_down() -> bool = Ls::is_head_down(self);
        fn is_grazing() -> bool = self.has(flags::GRAZING);
        fn is_pregnant() -> bool = self.has(flags::CALVING);
        fn is_calving() -> bool = Ls::is_calving(self);
        fn is_finding_its_feet() -> bool = self.own.finding_its_feet;
        fn is_happy() -> bool = self.na("LivestockAnimal.get_IsHappy", false);
        fn is_very_happy() -> bool = self.own.is_very_happy(&self.cv());
        fn is_starving() -> bool = self.own.is_starving();
        fn is_dependent() -> bool = self.own.is_dependent();
        fn is_protective_of_calf() -> bool = Ls::is_protective_of_calf(self);
        fn is_grazing_from_trough() -> bool = {
            let (o, mut e) = self.owner();
            o.is_grazing_from_trough(&mut e)
        };
        fn has_trough_food_left() -> bool = self.own.trough_fullness_stored > 0.0 || self.own.grazing_trough.is_some_and(|t| feed::can_eat_from(self.world(), self.entity, t, &self.own.params).is_some());
        fn can_breed() -> bool = self.own.is_adult() && self.own.is_male && !self.is_leading() && self.na("LivestockAnimal.CanBreed (male)", false);
        fn needs_food() -> bool = self.own.needs_food();
        fn needs_water() -> bool = self.own.needs_water();
        fn fullness() -> f32 = Ls::fullness(self);
        fn trough_fullness_ceiling() -> f32 = self.own.params.trough_fullness_ceiling;
        fn consume_search_radius() -> f32 = self.own.params.consume_search_radius;
        fn age_rest_duration_scale() -> f32 = Ls::age_rest_duration_scale(self);
        fn sleep_offset() -> f32 = self.own.sleep_offset();
        fn health_fraction() -> f32 = self.h.health;
        fn last_attacked_time() -> f32 = self.h.last_attacked;
        fn recently_heard_loud_noise() -> bool = self.own.recently_heard_loud_noise(self.time());
        fn heard_loud_noise_within(_range: f32) -> bool = self.na("LivestockAnimal.HeardLoudNoiseWithin", false);
        fn herd_mate_recently_hurt() -> bool = self.own.herd_mate_recently_hurt(self.time());
        fn home_position() -> V3 = {
            let (o, mut e) = self.owner();
            o.home_position(&mut e)
        };
        fn leading_player() -> Option<u64> = self.own.leading_player;
        fn curious_about() -> Option<u64> = {
            let trust = self.own.curious_about.map_or(0.0, |p| Ls::trust_of(self, p));
            let cv = self.cv();
            let (o, mut e) = self.owner();
            o.curious_about_now(&mut e, &cv, trust)
        };
        fn start_curious_follow() -> Option<u64> = {
            let cv = self.cv();
            let (o, mut e) = self.owner();
            o.start_curious_follow(&mut e, &cv)
        };
        fn stop_curious_follow() -> () = self.own.stop_curious_follow();
        // TODO(exact): the other brains' IsWalkingAfter (GetBrainsInSphere) isn't readable inside a tick
        fn count_walking_abreast(_player: u64) -> (i32, i32) = self.na("LivestockAnimal.CountWalkingAbreast (other brains)", (0, 0));
        fn acts_curious() -> bool = self.own.acts_curious();
        fn nearby_trusted_player() -> Option<u64> = {
            let cv = self.cv();
            let (o, mut e) = self.owner();
            o.nearby_trusted_player(&mut e, &cv)
        };
        fn would_follow_out_of_curiosity(player: Option<u64>) -> bool = {
            let trust = player.map_or(0.0, |p| Ls::trust_of(self, p));
            let cv = self.cv();
            let (o, mut e) = self.owner();
            o.would_follow_out_of_curiosity(&mut e, &cv, player, trust)
        };
        fn is_pulled_away_by(_player: u64) -> bool = self.na("LivestockAnimal.IsPulledAwayBy", false);
        fn estimated_speed_2d(player: u64) -> f32 = super::env_owner::entity_of(self.world(), player).map_or(0.0, |p| crate::entity::estimated::speed_2d(self.world(), p));
        fn remembered_aggressor() -> Option<u64> = Ls::remembered_aggressor(self);
        fn is_sore_at(id: u64) -> bool = Ls::is_sore_at(self, id);
        fn trust_of(player: u64) -> f32 = Ls::trust_of(self, player);
        fn has_protective_mother_nearby() -> bool = self.na("LivestockAnimal.HasProtectiveMotherNearby", false);
        fn has_dependents_nearby() -> bool = Ls::has_dependents_nearby(self);
        fn find_nearest_dependent(position: V3, within: f32) -> Option<u64> = Ls::find_nearest_dependent(self, position, within);
        fn find_herd_to_return_to() -> Option<u64> = Ls::find_herd_to_return_to(self);
        fn mother() -> Option<u64> = self.own.herd.mother;
        fn mother_next_position(mother: u64) -> V3 = self.entity_position(mother);
        fn try_get_herd_flee_heading() -> Option<V3> = {
            let (ok, h) = self.own.try_get_herd_flee_heading(self.time());
            ok.then_some(h)
        };
        fn try_get_herd_centroid() -> Option<V3> = self.herd_centroid();
        fn gather_resting_footprints(around: V3) -> Vec<Footprint> = self.w_footprints(around);
        fn resting_footprint_for(destination: V3, stopping_distance: f32) -> Footprint = self.w_footprint_for(destination, stopping_distance);
        fn find_food_troughs() -> Vec<u64> = self.w_deployables("HitchTrough", |env, t| env.can_eat_from(t));
        fn find_drink_barrels() -> Vec<u64> = self.w_deployables("LiquidContainer", |env, c| env.can_drink_from(c));
        fn is_drinkable_shore(p: V3) -> bool = self.w_drinkable_shore(p);
        fn can_eat_from(source: u64) -> bool = feed::can_eat_from(self.world(), self.entity, source, &self.own.params).is_some();
        fn is_hitch_trough(id: u64) -> bool = super::env_owner::entity_of(self.world(), id).is_some_and(|e| crate::deployable::ctx::is(self.world(), e, "HitchTrough"));
        fn can_drink_from(source: u64) -> bool = feed::can_drink_from(self.world(), self.entity, source, self.own.water_for_a_drink());
        fn consume_from_barrel(source: u64) -> () = {
            let drink = self.own.water_for_a_drink();
            self.drinks.push((source, drink));
        };
        fn set_resting(on: bool) -> () = Ls::set_resting(self, on);
        fn set_sleeping(on: bool) -> () = Ls::set_sleeping(self, on);
        fn set_lying_in(on: bool) -> () = Ls::set_lying_in(self, on);
        fn set_grazing(on: bool) -> () = self.set_head_down(flags::GRAZING, on);
        fn set_drinking(on: bool) -> () = self.set_head_down(flags::DRINKING, on);
        fn set_frisky(on: bool) -> () = Ls::set_frisky(self, on);
        fn set_grazing_from_trough(trough: Option<u64>) -> () = self.own.set_grazing_from_trough(trough);
        fn record_helping_source(from_trough: bool) -> () = self.own.record_helping_source(from_trough);
        fn mark_on_its_feet() -> () = {
            let now = self.time();
            self.own.mark_on_its_feet(now)
        };
        fn clear_spook() -> () = {
            let now = self.time();
            self.own.clear_spook(now)
        };
        fn take_startle() -> bool = self.own.take_startle();
        fn clear_herd_distress() -> () = {
            let now = self.time();
            self.own.clear_herd_distress(now)
        };
        fn publish_herd_flee_heading(heading: V3) -> () = {
            let (o, mut e) = self.owner();
            let _told = o.publish_herd_flee_heading(&mut e, heading);
            self.unported("LivestockAnimal.PublishHerdFleeHeading (herd mates told)")
        };
        fn tick_day_budget(activity: DayActivity, dt: f32) -> () = {
            let (o, e) = self.owner();
            o.tick_day_budget(&e, activity, dt)
        };
        fn record_death(_hit: Option<&Hit>) -> () = self.unported("LivestockCensus.RecordDeath");
        fn entity_exists(id: u64) -> bool = super::env_owner::entity_of(self.world(), id).is_some();
        fn entity_position(id: u64) -> V3 = {
            let (_, mut e) = self.owner();
            e.entity_position(id).unwrap_or_default()
        };
        fn entity_is_dead(id: u64) -> bool = combat_dead(self.world(), id);
        fn parent_entity(id: u64) -> Option<u64> = self.w_parent(id);
        fn center_point(id: u64) -> V3 = self.w_center_point(id).unwrap_or_default();
        fn is_player(id: u64) -> bool = self.w_is_player(id);
        fn is_combat_entity(id: u64) -> bool = self.w_is_combat(id);
        fn right() -> V3 = rsf_ai::math::rotate(AnimalEnv::rotation(self), [1.0, 0.0, 0.0]);
        fn is_non_npc_player(id: u64) -> bool = self.w_is_player(id);
        fn player_dead_or_npc(id: u64) -> bool = !self.w_is_player(id) || combat_dead(self.world(), id);
        fn in_safe_zone(id: u64) -> bool = {
            let p = self.entity_position(id);
            self.w_safe_zone(p)
        };
        fn own_in_safe_zone() -> bool = {
            let p = AnimalEnv::position(self);
            self.w_safe_zone(p)
        };
        fn is_protected_by_mount(_id: u64) -> bool = false;
        fn closest_point(p: V3) -> V3 = {
            let id = self.id;
            self.w_closest_point(id, p).unwrap_or(p)
        };
        fn players_in_sphere(centre: V3, radius: f32) -> Vec<u64> = self.w_players_in_sphere(centre, radius);
        fn mates_in_sphere(_centre: V3, _radius: f32) -> Vec<MateView> = self.na("Trans_CanBreed GetBrainsInSphere", Vec::new());
        fn water_depth_plain(p: V3) -> f32 = AnimalEnv::water_depth(self, p);
        fn check_sphere(p: V3, radius: f32, mask: i32) -> bool = self.w_check_sphere(p, radius, mask);
        fn line_of_sight(a: V3, b: V3, mask: i32, ignore: u64) -> bool = self.w_line_of_sight(a, b, mask, ignore);
        fn is_overgrazed(p: V3) -> bool = self.w_overgrazed(p);
        fn register_graze(p: V3) -> () = self.grazes.push(p);
        fn on_attacked(_target: u64, _damage: f32, _damage_type: i32) -> () = self.unported("BaseCombatEntity.OnAttacked (livestock attack)");
        fn do_push(_player: u64, _v: V3) -> () = self.unported("BasePlayer push");
        fn try_set_target(id: u64) -> () = Ls::try_set_target(self, id);
        fn target_in_water_cached(_id: u64) -> bool = false;
        fn is_frolicking(_id: u64) -> bool = self.na("LivestockAnimalFSM frolic (mate)", false);
        fn agent_navmesh_built() -> bool = self.h.nav.as_ref().is_some_and(rsf_nav::NavMesh::is_built) && self.nav_ready();
        fn agent_on_navmesh() -> bool = self.w_on_navmesh();
        fn agent_velocity_magnitude() -> f32 = self.h.parts.agent.as_ref().map_or(0.0, |a| rsf_ai::math::magnitude(a.velocity));
        fn agent_jog_speed() -> f32 = self.h.parts.agent.as_ref().map_or(0.0, |a| a.p.speeds[2]);
        fn agent_stopping_distance() -> f32 = self.h.parts.agent.as_ref().map_or(0.0, |a| a.p.stopping_distance);
        fn agent_destination() -> V3 = self.h.parts.agent.as_ref().map_or([0.0; 3], |a| a.destination());
        fn agent_emergency_deceleration() -> f32 = self.h.parts.agent.as_ref().map_or(0.0, |a| a.p.emergency_deceleration);
        fn agent_penalised_gait_speed(gait: i32) -> f32 = self.h.parts.agent.as_ref().map_or(0.0, |a| a.get_speed_for_gait(a.penalised_gait(gait)));
        fn agent_raycast(start: V3, end: V3) -> Option<V3> = match (self.h.parts.agent.as_ref(), self.h.nav.as_ref()) {
            (Some(a), Some(nav)) => a.raycast_between(nav, start, end),
            _ => None,
        };
        fn agent_can_reach(p: V3) -> bool = self.w_can_reach(p);
        fn world_to_nav(p: V3) -> V3 = p;
        fn nav_to_world(p: V3) -> V3 = p;
        fn is_at_topology(p: V3, topology: i32) -> bool = self.w_topology(p, topology);
        fn is_splat(p: V3, splats: i32) -> bool = self.w_splat(p, splats);
        fn is_biome(p: V3, biomes: i32) -> bool = self.w_biome(p, biomes);
    }
}

//! [`TargetEnv`] for the scientist's host: the senses' target and the world's facts about it.

use bevy_ecs::prelude::*;
use rsf_ai::agent::{Agent, DestParams, NavPath, space};
use rsf_ai::animal::env::Gait;
use rsf_ai::math::V3;
use rsf_ai::scientist::Voiceline;
use rsf_ai::scientist::grenade::THROWN_RECENTLY;
use rsf_ai::scientist::rush::Ally;
use rsf_ai::scientist::target::{Payload, TargetEnv};
use rsf_ai::sense::allies::can_be_seen_at_from;
use rsf_ai::senses::Senses;
use rsf_ai::vision::{Sight, SightWorld, Status};

use super::host::Host;
use crate::animal::brain::guard_env::TargetWater;
use crate::animal::brain::sight::{ServerSight, occluded};
use crate::base::flags;
use crate::combat::state::CombatState;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::moves::{BELT, MAIN};
use crate::physics::game_port::trace_realm;
use crate::truth::projectile::ammo_types;
use crate::truth::{ItemDefinitions, Prefabs};
use crate::weapons::thrown;
use crate::weapons::world_object::look_euler;
use crate::world::layers::TerrainLayers;

/// `Trans_TargetIsUndergeared.IsItemHighLevelWeapon`'s ammo, any bit of it.
const HIGH_LEVEL_AMMO: &str = "PISTOL_9MM, SHOTGUN_12GUAGE, RIFLE_556MM, ROCKET, MISSILE_SEEKING";

/// `State_ThrowGrenade.ValidateLandingPoint`'s.
const GRENADE_MASK: i32 = 1_218_519_297;

fn vec3(v: V3) -> rsf_physics::Vec3 {
    rsf_physics::v3(v[0], v[1], v[2])
}

impl Host {
    pub(super) fn with_senses<R>(&mut self, f: impl FnOnce(&mut Sight, &mut Senses, &ServerSight, f64) -> R) -> R {
        let sw = ServerSight { me: Some(self.e), ..ServerSight::new(&self.w, &self.ai) };
        f(&mut self.parts.sight, &mut self.parts.senses, &sw, self.sense_now)
    }

    /// port: Rust.Ai.Gen2.Trans_HeardNoise.EvaluateInternal
    #[crate::probe::hit]
    pub(super) fn heard_noise(&self, payload: &mut Payload) -> bool {
        let sw = ServerSight { me: Some(self.e), ..ServerSight::new(&self.w, &self.ai) };
        let Some(n) = self.parts.detect.find_most_relevant_noise(&self.parts.senses, &sw, self.sense_now) else { return false };
        (payload.position, payload.entity) = (Some(n.guessed_initiator_position), n.initiator);
        true
    }

    fn entity(&self, id: u64) -> Option<Entity> {
        self.w.resource::<NetIndex>().0.get(&NetId(id)).copied()
    }
}

/// port: Rust.Ai.Gen2.Trans_TargetIsUndergeared.IsItemHighLevelWeapon
#[crate::probe::hit]
fn is_high_level_weapon(world: &World, itemid: i32) -> bool {
    let gun = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.held_entity);
    let fields = gun.and_then(|p| world.resource::<Prefabs>().get(p)).and_then(|p| p.fields.projectile.as_ref());
    fields.is_some_and(|f| f.magazine.ammo_types & ammo_types(HIGH_LEVEL_AMMO) != 0)
}

impl TargetEnv for Host {
    fn find_target(&mut self) -> Option<u64> {
        self.with_senses(|s, senses, w, now| s.find_target(senses, w, now))
    }
    fn visibility_status(&mut self, id: u64) -> Option<Status> {
        self.with_senses(|s, senses, w, now| s.visibility_status(senses, w, id, now).cloned())
    }
    fn consume_surprise(&mut self, id: u64) -> Option<bool> {
        self.visibility_status(id)?;
        self.parts.sight.memory.get_mut(id).map(Status::try_consume_surprise)
    }
    fn in_water_cached(&mut self, id: u64) -> Option<bool> {
        let facts = ServerSight::new(&self.w, &self.ai).facts(id)?;
        let mounted = self.entity(id).is_some_and(|e| self.w.get::<crate::vehicle::Mounted>(e).is_some());
        let mut probe = TargetWater { facts: &facts, mounted, layers: self.w.get_resource::<TerrainLayers>() };
        let now = self.sense_now;
        self.parts.sight.memory.get_mut(id).map(|s| s.is_in_water_cached(&mut probe, now))
    }
    fn target_lkp(&mut self, height_offset: bool, predict: bool, ignore_crouch: bool) -> Option<V3> {
        self.with_senses(|s, senses, w, now| s.find_target_lkp(senses, w, height_offset, predict, ignore_crouch, now))
    }
    fn entity_position(&mut self, id: u64) -> Option<V3> {
        ServerSight::new(&self.w, &self.ai).body(id).map(|b| b.position)
    }
    fn non_npc_player(&mut self, id: u64) -> bool {
        ServerSight::new(&self.w, &self.ai).facts(id).is_some_and(|f| f.non_npc_player())
    }
    fn is_running(&mut self, player: u64) -> bool {
        self.entity(player).is_some_and(|e| crate::entity::player_move::is_running(&self.w, e))
    }
    fn health_fraction(&mut self, id: u64) -> Option<f32> {
        let e = self.entity(id).filter(|&e| crate::combat::skeleton::is_combat_entity(&self.w, e))?;
        Some(crate::combat::health_port::health_fraction(&self.w, e))
    }
    fn dealt_damage_within(&mut self, target: u64, seconds: f32) -> bool {
        let Some(s) = self.w.get::<CombatState>(self.e) else { return false };
        let now = crate::determinism::start::time(&self.w);
        s.last_dealt_damage_to.is_some() && s.last_dealt_damage_to == self.entity(target) && s.last_dealt_damage.is_some_and(|t| now - t < seconds)
    }
    fn has_high_level_weapon(&mut self, player: u64) -> bool {
        let Some(inv) = self.entity(player).and_then(|e| self.w.get::<PlayerInventory>(e)) else { return false };
        [BELT, MAIN].iter().flat_map(|&c| &inv.containers.0[c].items).any(|i| is_high_level_weapon(&self.w, i.itemid))
    }
    fn owner_position(&mut self) -> V3 {
        self.parts.agent.as_ref().map_or_else(|| self.pose(), |a| a.position)
    }
    fn is_reloading(&mut self) -> bool {
        super::gun::server_is_reloading(&self.w, self.e, &self.parts.gun)
    }
    fn blackboard_has(&mut self, key: &str) -> bool {
        self.parts.blackboard.has(key)
    }
    // TODO: NpcBarkComponent's voicelines; vanilla's are off too until an admin sets ai.npcbarksenabled
    fn bark(&mut self, _: Voiceline) {}
    fn world_to_nav_dir(&mut self, d: V3) -> V3 {
        space::dir_to_nav(self.parts.agent.as_ref().and_then(|a| a.space.as_ref()), d)
    }
    fn set_destination(&mut self, dst: V3, auto_braking: bool, gait: Gait) -> bool {
        let t = self.now as f32;
        let params = DestParams { gait: Some(gait), ..DestParams::default() };
        self.agent().is_some_and(|(a, nav): (&mut Agent, _)| a.set_destination_with(nav, dst, auto_braking, params, t))
    }
    fn world_to_nav(&mut self, p: V3) -> V3 {
        space::to_nav(self.parts.agent.as_ref().and_then(|a| a.space.as_ref()), p)
    }
    fn set_gait(&mut self, gait: Gait) {
        if let Some(a) = &mut self.parts.agent {
            a.set_gait(gait);
        }
    }
    fn closest_edge(&mut self, p: V3) -> Option<V3> {
        let (a, nav) = self.agent()?;
        a.closest_edge(nav, p)
    }
    fn calculate_path_between(&mut self, from: V3, to: V3) -> Option<NavPath> {
        let (a, nav) = self.agent()?;
        a.calculate_path_between(nav, from, to)
    }
    fn nav_ray_blocked(&mut self, from: V3, to: V3) -> bool {
        self.agent().is_some_and(|(a, nav)| a.raycast_between(nav, from, to).is_some())
    }
    fn set_target(&mut self, id: u64) {
        let facts = ServerSight::new(&self.w, &self.ai).facts(id);
        self.parts.senses.try_set_target(facts.as_ref(), true, self.sense_now);
    }
    fn forget_noises(&mut self) {
        self.parts.detect.forget_all_noises();
    }
    fn simulate_sighting(&mut self, id: u64, at: V3) {
        self.sighted(id, at);
    }
    fn perceived_allies(&mut self) -> Vec<Ally> {
        self.allies()
    }
    fn trigger_rush(&mut self, ally: u64, payload: Payload) -> bool {
        self.push(ally, payload)
    }
    fn trigger_search(&mut self, ally: u64, target: u64) {
        self.search_along(ally, target);
    }
    fn other_scientists(&mut self, centre: V3, radius: f32) -> Vec<V3> {
        self.others_heading(centre, radius)
    }
    fn line_occluded(&mut self, a: V3, b: V3) -> bool {
        ServerSight::new(&self.w, &self.ai).line_occluded(a, b)
    }
    fn abandon_zone(&mut self) {
        self.parts.zone.component.abandon_zone();
    }
    fn can_be_seen_at_from(&mut self, potential: V3, target: V3) -> bool {
        can_be_seen_at_from(&mut ServerSight::new(&self.w, &self.ai), potential, target)
    }
    fn can_shoot_from_at(&mut self, from: V3, target: V3) -> bool {
        !occluded(&self.w, from, target, super::gun::SHOT_MASK)
    }
    /// port: NPCHumanoidAnimController.set_IsCrouching
    #[crate::probe::hit]
    fn set_crouching(&mut self, crouching: bool) {
        flags::set(&mut self.w, self.e, flags::RESERVED5, crouching);
    }
    fn best_cover_point(&mut self, hide_from: V3, max_range: f32) -> Option<(u64, V3)> {
        self.cover_point(hide_from, max_range)
    }
    fn hold_cover(&mut self, point: u64) {
        self.claim_cover(point, true);
    }
    fn release_cover(&mut self, point: u64) {
        self.claim_cover(point, false);
    }
    fn eye_position(&mut self) -> V3 {
        let at = self.owner_position();
        super::eye_position(&self.w, self.e, at)
    }
    fn pause_agent(&mut self) {
        if let Some(a) = &mut self.parts.agent {
            a.pause();
        }
    }
    fn unpause_agent(&mut self) {
        if let Some((a, nav)) = self.agent() {
            a.unpause(nav);
        }
    }
    fn move_agent(&mut self, delta: V3) {
        let Some((a, nav)) = self.agent() else { return };
        if !a.shift(nav, delta) {
            return;
        }
        let (p, q, can_open) = (a.position, a.rotation, a.p.can_open_doors);
        super::host::place(&mut self.w, self.e, p, q);
        super::doors::try_open_doors(&mut self.w, self.e, can_open);
    }
    fn angular_speed(&mut self) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, |a| a.p.angular_speed)
    }
    fn set_angular_speed(&mut self, v: f32) {
        if let Some(a) = &mut self.parts.agent {
            a.p.angular_speed = v;
        }
    }
    fn shooting_allowed(&mut self) -> bool {
        self.parts.gun.shooting.allow_shooting
    }
    fn allow_shooting(&mut self, allow: bool) {
        self.parts.gun.shooting.allow_shooting = allow;
    }
    fn trace_grenade(&mut self, from: V3, direction: V3, radius: f32, length: f32) -> Option<V3> {
        let me = self.w.get::<Networkable>(self.e).map(|n| n.id.0);
        let hit = trace_realm(&self.w, vec3(from), vec3(direction), radius, length, GRENADE_MASK, me)?;
        Some([hit.point.x, hit.point.y, hit.point.z])
    }
    fn spawn_grenade(&mut self, prefab: &str, at: V3, velocity: V3) -> bool {
        let velocity = vec3(velocity);
        let Some(e) = thrown::create(&mut self.w, prefab, vec3(at), look_euler(velocity), velocity, Some(self.e)) else { return false };
        thrown::spawn_thrown(&mut self.w, e, self.e, 0, rsf_physics::Vec3::ZERO);
        true
    }
    fn note_grenade(&mut self, ally: Option<u64>, cooldown: f32) {
        let now = self.sense_now as f32;
        let Some(id) = ally else { return self.parts.blackboard.add(now, THROWN_RECENTLY, cooldown) };
        if let Some(e) = self.entity(id)
            && let Some(b) = super::blackboard(&mut self.w, e)
        {
            b.add(now, THROWN_RECENTLY, cooldown);
        }
    }
    fn set_shooting(&mut self, allow: bool, accurate: bool) {
        self.parts.gun.shooting.allow_shooting = allow;
        self.parts.gun.shooting.allow_being_accurate = accurate;
    }
    fn set_only_shoot_if_visible(&mut self, only: bool) {
        self.parts.gun.shooting.only_shoot_if_target_is_visible = only;
    }
}

//! The live brain's host: [`Live`] answers rsf-npc's `Host` (clock, Random, entity facts, senses,
//! `IAIAttack`) and `FleeNav` from the world; `Nav` is nav.rs, `SenseHost` sense.rs, `AgentHost`
//! agent.rs, `Arms` arms.rs.

use bevy_ecs::prelude::*;
use rsf_ai::math::V3;
use rsf_nav::NavMesh;
use rsf_npc::host::{Combat, Host};
use rsf_npc::nav::FleeNav;
use rsf_npc::sense_query::best_target;

use super::Body;
use crate::combat::hurt::LastAttacked;
use crate::entity::player::{Player, life};
use crate::entity::{NetId, NetIndex, Networkable, Transform};

/// `BaseEntity.Flags.Reserved3`.
const RESERVED3: i32 = 1 << 15;

pub(crate) struct Live<'w> {
    pub w: &'w mut World,
    pub e: Entity,
    pub uid: u64,
    pub b: &'w mut Body,
    /// The bound navmesh (`navs.mesh(b.bound)`).
    pub nav: Option<&'w NavMesh>,
    pub navs: crate::npc::navbuild::indnav::Navs<'w>,
    pub data: &'w super::data::NpcData,
    /// `AIPoint.SetUsedBy` claims: point → (owner, until).
    pub used: &'w mut std::collections::HashMap<u64, (u64, f32)>,
    pub zones: &'w mut Vec<rsf_npc::zone::Zone>,
}

pub(super) fn v(p: crate::math::Vec3) -> V3 {
    [p.x, p.y, p.z]
}

pub(super) fn pv(p: rsf_physics::Vec3) -> V3 {
    [p.x, p.y, p.z]
}

impl Live<'_> {
    /// `Time.time`: lockstep's clock, as the think and movement invokes (see `LockstepAttackClock`).
    pub fn now(&self) -> f32 {
        crate::determinism::start::time(self.w)
    }

    /// A sim-clock stamp (`lastAttackedTime`, `lastDealtDamageTime`) on [`Self::now`]'s clock.
    fn on_brain_clock(&self, t: f32) -> f32 {
        t - (self.w.resource::<crate::sim::SimTime>().seconds() - self.now())
    }

    /// `Time.realtimeSinceStartup`.
    pub fn rt(&self) -> f32 {
        crate::sim::real_time(self.w, self.now())
    }

    pub fn ent(&self, id: u64) -> Option<Entity> {
        self.w.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|&e| self.w.get_entity(e).is_ok())
    }

    pub fn pos_of(&self, id: u64) -> Option<V3> {
        self.ent(id).and_then(|e| self.w.get::<Transform>(e)).map(|t| v(t.position))
    }

    pub fn me(&self) -> V3 {
        self.w.get::<Transform>(self.e).map_or([0.0; 3], |t| v(t.position))
    }

    /// `BasePlayer` (NPCs included).
    pub fn is_player_like(&self, e: Entity) -> bool {
        self.w.get::<Player>(e).is_some() || crate::npc::is(self.w, e)
    }

    pub fn health_of(&self, e: Entity) -> (f32, f32, bool) {
        let w = &*self.w;
        if let Some(p) = w.get::<Player>(e) {
            let max = 100.0;
            return (p.health, p.health / max, p.lifestate == life::DEAD);
        }
        let Some(c) = w.get::<crate::combat::hurt::Combat>(e) else { return (0.0, 0.0, false) };
        let max = w.get::<Networkable>(e).and_then(|n| w.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.start_health).filter(|&m| m > 0.0);
        (c.health, max.map_or(1.0, |m| c.health / m), c.dead)
    }

    fn senses_with<R>(&mut self, f: impl FnOnce(&mut rsf_npc::senses::Senses, &mut Self) -> R) -> R {
        let mut s = std::mem::take(&mut self.b.senses);
        let r = f(&mut s, self);
        self.b.senses = s;
        r
    }

    fn nearest_in(&mut self, pick: fn(&rsf_npc::sense_memory::SenseMemory) -> &Vec<u64>, range: f32) -> Option<u64> {
        self.senses_with(|s, h| {
            let list = pick(&s.memory).clone();
            s.nearest(&list, range, h)
        })
    }

    fn set_flag(&mut self, bit: i32, on: bool) {
        crate::weapons::explosive::set_flag(self.w, self.e, bit, on);
    }
}

impl Host for Live<'_> {
    fn time(&self) -> f32 {
        self.now()
    }
    fn realtime(&self) -> f32 {
        self.rt()
    }
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.w, site, min, max)
    }
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.w, site, min, max)
    }
    fn position(&mut self, id: u64) -> Option<V3> {
        self.pos_of(id)
    }
    fn combat(&mut self, id: u64) -> Option<Combat> {
        let e = self.ent(id)?;
        let (health, health_fraction, is_dead) = self.health_of(e);
        let combat = self.w.get::<Player>(e).is_some() || self.w.get::<crate::combat::hurt::Combat>(e).is_some();
        let s = self.w.get::<crate::combat::state::CombatState>(e);
        let id = |x: Option<Entity>| x.and_then(|x| self.w.get::<Networkable>(x)).map(|n| n.id.0);
        combat.then(|| Combat {
            last_attacked_time: self.w.get::<LastAttacked>(e).map_or(f32::NEG_INFINITY, |a| self.on_brain_clock(a.0)),
            last_attacker: id(s.and_then(|s| s.last_attacker)),
            last_dealt_damage_time: s.and_then(|s| s.last_dealt_damage).map_or(f32::NEG_INFINITY, |t| self.on_brain_clock(t)),
            last_dealt_damage_to: id(s.and_then(|s| s.last_dealt_damage_to)),
            health,
            health_fraction,
            is_player: self.is_player_like(e),
            is_dead,
        })
    }
    fn layer(&mut self, id: u64) -> i32 {
        // Player (Server); TODO: other entities' layers (only 8/21 are tested)
        self.ent(id).filter(|&e| self.is_player_like(e)).map_or(0, |_| 17)
    }
    fn is_reloading(&mut self, id: u64) -> Option<bool> {
        self.ent(id).filter(|&e| crate::npc::is(self.w, e)).map(|_| false)
    }
    fn is_mounted(&mut self, id: u64) -> Option<bool> {
        let e = self.ent(id)?;
        self.is_player_like(e).then(|| self.w.get::<crate::vehicle::mount::Mounted>(e).is_some())
    }
    fn owner_attacks(&self) -> bool {
        true
    }
    fn ammo_fraction(&mut self) -> Option<f32> {
        Some(self.ammo_fraction_left())
    }
    fn best_target(&mut self) -> Option<Option<u64>> {
        let (me, eyes, fwd) = (self.me(), self.eyes(), self.body_forward());
        let (range, cone) = (self.b.senses.p.max_range, self.b.senses.p.vision_cone);
        Some(self.senses_with(|s, h| best_target(s, me, eyes, fwd, range, cone, h)))
    }
    fn is_target_in_range(&mut self, target: u64) -> Option<bool> {
        Some(self.target_in_range(target).0)
    }
    fn attack_tick(&mut self, delta: f32, target: Option<u64>, los: bool) {
        let mut f = self.b.fire;
        tracing::trace!(target: "rsf_server::npc", "npc attack f{} {} d {delta} t {target:?} los {los} aimed {}",
            self.w.resource::<crate::sim::SimTime>().frame, self.uid, f.target_aimed_duration);
        f.tick_attack(self, delta, target, los);
        self.b.fire = f;
    }
    fn senses_update(&mut self) {
        self.senses_with(|s, h| s.update(h));
    }
    fn nearest_player(&mut self, range: f32) -> Option<u64> {
        self.nearest_in(|m| &m.players, range)
    }
    fn nearest_threat(&mut self, range: f32) -> Option<u64> {
        self.nearest_in(|m| &m.threats, range)
    }
    fn nearest_target(&mut self, range: f32) -> Option<u64> {
        self.nearest_in(|m| &m.targets, range)
    }
    fn is_los(&mut self, id: Option<u64>) -> bool {
        self.b.senses.memory.is_los(id)
    }
    fn time_since_threat(&mut self) -> f32 {
        self.rt() - self.b.senses.last_threat_timestamp
    }
    fn target_lost_range(&self) -> f32 {
        self.b.senses.p.target_lost_range
    }
    fn ignore_safe_zone_players(&self) -> bool {
        self.b.senses.p.ignore_safe_zone_players
    }
    fn in_safe_zone(&mut self, id: u64) -> bool {
        self.ent(id).is_some_and(|e| crate::world::safe_zone_trigger::entity_in_safe_zone(self.w, e))
    }
    fn blinded(&mut self) -> bool {
        false
    }
}

impl FleeNav for Live<'_> {
    fn best_roam_position(&mut self, anchor: V3, fallback: V3, min: f32, max: f32, from_anchor: bool) -> V3 {
        self.roam_position(anchor, fallback, min, max, from_anchor)
    }
    fn best_flee_position(&mut self, from: u64, _fallback: V3, min: f32, max: f32) -> Option<V3> {
        self.flee_position(from, min, max)
    }
    fn update_interval_elapsed(&mut self, interval: f32) -> bool {
        self.b.navigator.update_interval_elapsed(interval, self.now())
    }
    fn stopping_distance(&mut self) -> f32 {
        self.b.navigator.stopping_distance
    }
    fn set_stopping_distance(&mut self, d: f32) {
        self.b.navigator.stopping_distance = d;
        if let Some(a) = &mut self.b.agent {
            a.p.stopping_distance = d;
        }
    }
    fn set_reserved3(&mut self, on: bool) {
        self.set_flag(RESERVED3, on);
    }
    fn can_attack(&mut self, target: u64) -> bool {
        self.melee_can_attack(target)
    }
    fn start_attacking(&mut self, target: u64) {
        self.melee_attack(target);
    }
    fn stop_attacking(&mut self) {}
    fn beancans_allowed(&mut self) -> bool {
        self.now() >= self.w.get_resource::<super::throw::NextBeanCan>().map_or(0.0, |n| n.0)
    }
    fn try_use_thrown_weapon(&mut self, target: u64, attack_rate: f32) -> bool {
        let mut t = self.b.thrower;
        let ok = t.try_use(self, target, attack_rate);
        self.b.thrower = t;
        ok
    }
    fn aiming(&mut self) -> bool {
        self.b.eyes.aiming
    }
    fn roam_around_home_point(&mut self) -> bool {
        let prefab = self.w.get::<crate::entity::Networkable>(self.e).map(|n| n.prefab_id);
        prefab.and_then(|p| self.w.resource::<crate::truth::Prefabs>().get(p)).is_some_and(|i| i.fields.npc.roam_around_home_point)
    }
}

//! The owner `LivestockAnimal`'s side of the env: rsf-ai's `Livestock` members over an
//! [`OwnEnv`] (its flags as ours' FSM set them, the herd snapshot, the world for reads).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::herd::{HerdEnv, Mate};
use rsf_ai::livestock::{Convars, Livestock, LivestockEnv, Need, flags};
use rsf_ai::math::{self, V3};
use rsf_ai::senses::Senses;

use super::host::Ls;
use crate::entity::{NetId, NetIndex, Transform};

/// What `Livestock`'s members read: the owner's flags (and their changes), the clock, the herd.
pub struct OwnEnv<'a> {
    pub now: f32,
    pub flags: &'a mut u32,
    pub changes: &'a mut Vec<(u32, bool)>,
    pub night: bool,
    pub id: u64,
    pub pos: V3,
    pub prefab_id: u32,
    pub herd: &'a [Mate],
    pub bodies: &'a [super::herd::Body],
    pub world: &'a World,
    pub wants_to_be_alone: bool,
}

impl OwnEnv<'_> {
    pub fn reborrow(&mut self) -> OwnEnv<'_> {
        OwnEnv { flags: &mut *self.flags, changes: &mut *self.changes, ..*self }
    }
}

/// [`Ls::split`]'s owner side: rsf-ai's owner, its env, the tick's familiarity (host.rs `fam`).
pub struct Owner<'a> {
    pub o: &'a mut Livestock,
    pub env: OwnEnv<'a>,
    pub fam: &'a mut crate::livestock::familiarity::Familiarity,
    pub credits: &'a mut Vec<(u64, f32, f32)>,
    pub adopted: &'a mut Option<u64>,
    pub calls: &'a mut Vec<super::defence::MateCall>,
}

pub fn entity_of(world: &World, id: u64) -> Option<Entity> {
    world.get_resource::<NetIndex>()?.0.get(&NetId(id)).copied()
}

pub fn combat_dead(world: &World, id: u64) -> bool {
    entity_of(world, id).and_then(|e| world.get::<crate::combat::hurt::Combat>(e)).is_some_and(|c| c.dead)
}

impl LivestockEnv for OwnEnv<'_> {
    fn time(&self) -> f32 {
        self.now
    }
    fn has_flag(&self, flag: u32) -> bool {
        *self.flags & flag != 0
    }
    fn set_flag_networked(&mut self, flag: u32, value: bool) {
        if value { *self.flags |= flag } else { *self.flags &= !flag }
        self.changes.push((flag, value));
    }
    fn is_night(&self) -> bool {
        self.night
    }
    fn entity_exists(&mut self, id: u64) -> bool {
        entity_of(self.world, id).is_some()
    }
    fn entity_position(&mut self, id: u64) -> Option<V3> {
        if let Some(m) = self.herd.iter().find(|m| m.id == id) {
            return Some(m.position);
        }
        let e = entity_of(self.world, id)?;
        self.world.get::<Transform>(e)?;
        let p = crate::entity::bounds::world_frame(self.world, e).0;
        Some([p.x, p.y, p.z])
    }
    fn is_destroyed(&mut self, id: u64) -> bool {
        entity_of(self.world, id).is_none()
    }
    fn is_dead(&mut self, id: u64) -> bool {
        combat_dead(self.world, id)
    }
    fn own_is_dead(&mut self) -> bool {
        combat_dead(self.world, self.id)
    }
    fn own_position(&mut self) -> V3 {
        self.pos
    }
    fn player_dead_sleeping_or_destroyed(&mut self, id: u64) -> bool {
        let Some(e) = entity_of(self.world, id) else { return true };
        combat_dead(self.world, id) || crate::entity::player_flags::is_sleeping(self.world, e)
    }
    fn own_id(&self) -> u64 {
        self.id
    }
}

impl HerdEnv for OwnEnv<'_> {
    fn own_prefab_id(&self) -> u32 {
        self.prefab_id
    }
    // TODO(exact): vanilla's order is the brain grid's (Query.Server.GetBrainsInSphere); ours is by net id
    fn brains_in_sphere(&mut self, centre: V3, radius: f32) -> Vec<Mate> {
        self.herd.iter().filter(|m| math::distance(m.position, centre) <= radius).cloned().collect()
    }
    fn mate(&mut self, id: u64) -> Option<Mate> {
        self.herd.iter().find(|m| m.id == id).cloned()
    }
    fn once_perceived_animals(&mut self) -> Option<Vec<(Mate, Option<V3>)>> {
        None
    }
    fn fsm_wants_to_be_alone(&mut self) -> bool {
        self.wants_to_be_alone
    }
}

impl Ls {
    /// The owner and its env, borrowed apart.
    pub fn owner(&mut self) -> (&mut Livestock, OwnEnv<'_>) {
        let (o, _) = self.split();
        (o.o, o.env)
    }

    /// [`Ls::owner`] plus the animal's `SenseComponent`.
    pub fn owner_senses(&mut self) -> (Owner<'_>, &mut Senses) {
        let (o, parts) = self.split();
        (o, &mut parts.senses)
    }

    /// The owner apart from the host's parts (a sense tick holds those).
    pub fn split(&mut self) -> (Owner<'_>, &mut super::super::Parts) {
        let pos = rsf_ai::animal::env::AnimalEnv::position(&mut self.h);
        let wants = rsf_ai::livestock_fsm::wants_to_be_alone(self.cur, &self.handles);
        let world = self.w.get();
        let env = OwnEnv {
            now: self.h.now as f32,
            flags: &mut self.flags,
            changes: &mut self.flag_changes,
            night: crate::metabolism::sun::is_night(world),
            id: self.id,
            pos,
            prefab_id: self.prefab_id,
            herd: &self.herd,
            bodies: &self.bodies,
            world,
            wants_to_be_alone: wants,
        };
        let o = Owner { o: &mut self.own, env, fam: &mut self.fam, credits: &mut self.credits, adopted: &mut self.adopted, calls: &mut self.sensed_calls };
        (o, &mut self.h.parts)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TickFrailty — InitFrailty's (restore.rs) and the needs
    /// queue's (mod.rs `tick_frailty`), on the brain's agent and roam.
    #[crate::probe::hit]
    pub fn tick_frailty(&mut self) {
        let cv = self.cv();
        let (o, mut env) = self.owner();
        let (penalty, scale) = o.frailty(&mut env, &cv);
        if let Some(a) = self.h.parts.agent.as_mut() {
            a.gait_penalty = penalty;
        }
        if let Some(b) = self.b.as_mut() {
            b.roam.set_home_radius_scale(&mut b.roam_authored, scale);
        }
    }

    pub fn cv(&self) -> std::sync::Arc<Convars> {
        crate::livestock::convars::of(self.world())
    }

    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    pub fn fullness(&self) -> f32 {
        self.own.need(Need::Fullness)
    }

    pub fn is_infant(&self) -> bool {
        self.own.is_infant()
    }

    pub fn is_lying_down(&mut self) -> bool {
        let (o, e) = self.owner();
        o.is_lying_down(&e)
    }

    pub fn is_off_its_feet(&mut self) -> bool {
        let (o, e) = self.owner();
        o.is_off_its_feet(&e)
    }

    pub fn is_settling_down(&mut self) -> bool {
        let (o, e) = self.owner();
        o.is_settling_down(&e)
    }

    pub fn is_head_down(&mut self) -> bool {
        let (o, e) = self.owner();
        o.is_head_down(&e)
    }

    pub fn set_head_down(&mut self, flag: u32, down: bool) {
        let (o, mut e) = self.owner();
        o.set_head_down_flag(&mut e, flag, down);
    }

    pub fn set_resting(&mut self, on: bool) {
        let (o, mut e) = self.owner();
        o.set_resting(&mut e, on);
    }

    pub fn set_sleeping(&mut self, on: bool) {
        let (o, mut e) = self.owner();
        o.set_sleeping(&mut e, on);
    }

    pub fn set_lying_in(&mut self, on: bool) {
        let (o, mut e) = self.owner();
        o.set_lying_in(&mut e, on);
    }

    pub fn set_frisky(&mut self, on: bool) {
        let (_, mut e) = self.owner();
        Livestock::set_frisky(&mut e, on);
    }

    pub fn remembered_aggressor(&mut self) -> Option<u64> {
        let cv = self.cv();
        let (o, mut e) = self.owner();
        o.try_get_remembered_aggressor(&mut e, &cv)
    }

    pub fn is_sore_at(&mut self, id: u64) -> bool {
        let cv = self.cv();
        let (o, mut e) = self.owner();
        o.is_sore_at(&mut e, &cv, Some(id))
    }

    pub fn find_herd_to_return_to(&mut self) -> Option<u64> {
        let (o, mut e) = self.owner();
        o.find_herd_to_return_to(&mut e).map(|m| m.id)
    }

    pub fn is_protective_of_calf(&mut self) -> bool {
        let cv = self.cv();
        let (o, mut e) = self.owner();
        o.is_protective_of_calf(&mut e, &cv)
    }

    pub fn has_dependents_nearby(&mut self) -> bool {
        let (o, mut e) = self.owner();
        o.has_dependents_nearby(&mut e)
    }

    pub fn find_nearest_dependent(&mut self, centre: V3, within: f32) -> Option<u64> {
        let (o, mut e) = self.owner();
        o.find_nearest_dependent_around(&mut e, centre, within).map(|m| m.id)
    }

    pub fn herd_centroid(&mut self) -> Option<V3> {
        let (o, mut e) = self.owner();
        let (ok, c) = o.try_get_herd_centroid(&mut e);
        ok.then_some(c)
    }

    pub fn is_calving(&mut self) -> bool {
        let (o, e) = self.owner();
        o.is_calving(&e)
    }

    pub fn age_rest_duration_scale(&mut self) -> f32 {
        let cv = self.cv();
        let (o, mut e) = self.owner();
        o.age_rest_duration_scale(&mut e, &cv)
    }

    pub fn is_leading(&self) -> bool {
        self.has(flags::LEADING)
    }
}

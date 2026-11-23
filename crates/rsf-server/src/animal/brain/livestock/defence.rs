//! The owner side of `LivestockAnimal.Hurt` on the shadow (rsf-ai livestock/defence.rs): the
//! victim's grudge, then AlertHerdOfDistress. Mate calls are queued and run on each mate after the
//! victim's turn: AlertHerdOfDistress is Hurt's last call, and per mate the order is kept.

use bevy_ecs::prelude::*;
use rsf_ai::livestock::defence::{Attacker, DefenceEnv, Hit, SensedPlayer};
use rsf_ai::livestock::herd::{HerdEnv, Mate};
use rsf_ai::livestock::sync::SyncQueue;
use rsf_ai::livestock::trust::TrustEnv;
use rsf_ai::livestock::LivestockEnv;
use rsf_ai::math::V3;
use rsf_ai::senses::Senses;
use rsf_ai::vision::SightWorld;

use super::super::Ai;
use super::super::sight::ServerSight;
use super::env_owner::{OwnEnv, entity_of};
use super::host::Ls;
use crate::combat::hurt::Combat;
use crate::entity::player::Player;

/// A call on another animal, from the victim's AlertHerdOfDistress loop.
#[derive(Debug, Clone, Copy)]
pub enum MateCall {
    HerdMateHurt { mate: u64, attacker: Option<u64>, victim: u64 },
    /// `item.IsDependent && !item.IsMyDependent(this)` → `item.Spook()`; IsMyDependent is the mate's.
    SpookUnlessMine { mate: u64, victim: u64 },
}

impl MateCall {
    pub fn mate(&self) -> u64 {
        match *self {
            Self::HerdMateHurt { mate, .. } | Self::SpookUnlessMine { mate, .. } => mate,
        }
    }
}

struct DefEnv<'a> {
    own: OwnEnv<'a>,
    senses: &'a mut Senses,
    sight: ServerSight<'a>,
    calls: Vec<MateCall>,
    unported: Vec<&'static str>,
}

/// rsf-ai `Livestock::hurt` (`LivestockAnimal.Hurt`'s owner side, after `base.Hurt`) on `ls`; returns the mate calls.
pub fn victim_hurt(world: &World, ai: Option<&Ai>, ls: &mut Ls, initiator: Option<u64>) -> Vec<MateCall> {
    let player = initiator.filter(|&i| entity_of(world, i).is_some_and(|e| world.get::<Player>(e).is_some()));
    let hit = Hit { initiator, initiator_player: player };
    with_env(world, ai, ls, |o, env, cv| o.hurt(env, cv, Some(hit)))
}

/// Runs one queued call on `ls`, the mate it names.
pub fn mate_call(world: &World, ai: Option<&Ai>, ls: &mut Ls, call: MateCall) {
    let now = ls.h.now as f32;
    let calls = with_env(world, ai, ls, |o, env, cv| match call {
        MateCall::HerdMateHurt { attacker, victim, .. } => {
            let v = env.own.mate(victim);
            o.on_herd_mate_hurt(env, cv, attacker, v);
        }
        MateCall::SpookUnlessMine { victim, .. } => {
            if !env.own.mate(victim).is_some_and(|v| o.is_my_dependent(&env.own, &v)) {
                o.spook(now);
            }
        }
    });
    debug_assert!(calls.is_empty(), "a mate's OnHerdMateHurt/Spook alerts no one");
}

fn with_env(
    world: &World,
    ai: Option<&Ai>,
    ls: &mut Ls,
    f: impl FnOnce(&mut rsf_ai::livestock::Livestock, &mut DefEnv<'_>, &rsf_ai::livestock::Convars),
) -> Vec<MateCall> {
    let cv = ls.cv();
    let me = ls.entity;
    let Some(ai) = ai else {
        ls.unported("LivestockAnimal.Hurt (no Ai resource)");
        return Vec::new();
    };
    let (o, own, senses) = ls.owner_senses();
    let sight = ServerSight { me: Some(me), ..ServerSight::new(world, ai) };
    let mut env = DefEnv { own, senses, sight, calls: Vec::new(), unported: Vec::new() };
    f(o, &mut env, &cv);
    let (calls, unported) = (env.calls, env.unported);
    for u in unported {
        ls.unported(u);
    }
    calls
}

impl DefEnv<'_> {
    fn now(&self) -> f64 {
        f64::from(self.own.now)
    }
}

impl LivestockEnv for DefEnv<'_> {
    fn time(&self) -> f32 {
        self.own.time()
    }
    fn has_flag(&self, flag: u32) -> bool {
        self.own.has_flag(flag)
    }
    fn set_flag_networked(&mut self, flag: u32, value: bool) {
        self.own.set_flag_networked(flag, value)
    }
    fn is_night(&self) -> bool {
        self.own.is_night()
    }
    fn entity_exists(&mut self, id: u64) -> bool {
        self.own.entity_exists(id)
    }
    fn entity_position(&mut self, id: u64) -> Option<V3> {
        self.own.entity_position(id)
    }
    fn is_destroyed(&mut self, id: u64) -> bool {
        self.own.is_destroyed(id)
    }
    fn is_dead(&mut self, id: u64) -> bool {
        self.own.is_dead(id)
    }
    fn own_is_dead(&mut self) -> bool {
        self.own.own_is_dead()
    }
    fn own_position(&mut self) -> V3 {
        self.own.own_position()
    }
    fn player_dead_sleeping_or_destroyed(&mut self, id: u64) -> bool {
        self.own.player_dead_sleeping_or_destroyed(id)
    }
    fn own_id(&self) -> u64 {
        self.own.own_id()
    }
}

impl HerdEnv for DefEnv<'_> {
    fn own_prefab_id(&self) -> u32 {
        self.own.own_prefab_id()
    }
    fn brains_in_sphere(&mut self, centre: V3, radius: f32) -> Vec<Mate> {
        self.own.brains_in_sphere(centre, radius)
    }
    fn mate(&mut self, id: u64) -> Option<Mate> {
        self.own.mate(id)
    }
    fn once_perceived_animals(&mut self) -> Option<Vec<(Mate, Option<V3>)>> {
        self.own.once_perceived_animals()
    }
    fn fsm_wants_to_be_alone(&mut self) -> bool {
        self.own.fsm_wants_to_be_alone()
    }
}

// Trust and familiarity are a player attacker's path; predators never reach them.
impl TrustEnv for DefEnv<'_> {
    fn has_livestock_handling(&mut self, _player: u64) -> Option<bool> {
        self.unported.push("LivestockAnimal trust (player attacker)");
        None
    }
    fn cupboard_authed(&mut self, _tc: u64, _user_id: u64) -> bool {
        self.unported.push("LivestockAnimal trust (player attacker)");
        false
    }
    fn cupboard_recent_group_member(&mut self, _tc: u64, _user_id: u64) -> bool {
        self.unported.push("LivestockAnimal trust (player attacker)");
        false
    }
    fn has_relationship_manager(&mut self) -> bool {
        self.unported.push("LivestockAnimal trust (player attacker)");
        false
    }
    fn team_of(&mut self, _user_id: u64) -> Option<u64> {
        self.unported.push("LivestockAnimal trust (player attacker)");
        None
    }
}

impl SyncQueue for DefEnv<'_> {
    fn queue_sync_var(&mut self, _id: u8) {}
}

impl DefenceEnv for DefEnv<'_> {
    fn combat_attacker(&mut self, id: u64) -> Option<Attacker> {
        let w = self.own.world;
        let c = w.get::<Combat>(entity_of(w, id)?)?;
        Some(Attacker { dead: c.dead, livestock: self.own.mate(id) })
    }
    fn player(&mut self, id: u64) -> Option<SensedPlayer> {
        let w = self.own.world;
        if entity_of(w, id).is_some_and(|e| w.get::<Player>(e).is_some()) {
            self.unported.push("LivestockAnimal familiarity (player attacker)");
        }
        None
    }
    fn add_familiarity(&mut self, _user_id: u64, _seconds: f32) {
        self.unported.push("LivestockAnimal.AddFamiliarity");
    }
    fn sense_can_target(&mut self, id: u64) -> Option<bool> {
        let f = self.sight.facts(id);
        Some(self.senses.can_target(f.as_ref(), self.now()))
    }
    fn sense_try_set_target(&mut self, id: u64) {
        let (f, now) = (self.sight.facts(id), self.now());
        self.senses.try_set_target(f.as_ref(), true, now);
    }
    fn in_safe_zone(&mut self) -> bool {
        crate::spawn::checks_port::is_in_safe_zone(self.own.world, super::env_world::p3(self.own.pos))
    }
    fn stop_leading(&mut self) {
        self.unported.push("LivestockAnimal.StopLeading");
    }
    fn building_privilege(&mut self) -> Option<u64> {
        self.unported.push("LivestockAnimal.GetBuildingPrivilege");
        None
    }
    fn mate_on_herd_mate_hurt(&mut self, mate: u64, attacker: Option<u64>, victim: u64) {
        self.calls.push(MateCall::HerdMateHurt { mate, attacker, victim });
    }
    /// Gotcha: always false here; the queued Spook re-asks the mate (`MateCall::SpookUnlessMine`).
    fn mate_is_my_dependent(&mut self, _mate: u64, _candidate: u64) -> bool {
        false
    }
    fn mate_spook(&mut self, mate: u64) {
        let victim = self.own.id;
        self.calls.push(MateCall::SpookUnlessMine { mate, victim });
    }
}

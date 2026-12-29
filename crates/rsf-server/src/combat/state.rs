//! Per-entity combat state beyond health: who hit it last and how (`lastAttacker`, `lastDamage`,
//! `lastDealtDamageTime`), hostility, a player's wounding variables, respawn cooldown, the cached
//! death blow and the previous life; and the health setters with `OnHealthChanged`.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_proto::generated::protobuf::{PlayerLifeStory, PlayerLifeStoryDeathInfo};

use super::hit::HitInfo;
use super::hurt::{Combat, set_health};
use super::metabolism::Metabolism;
use crate::entity::player::{Player, life};
use crate::entity::{Networkable, rpc};
use crate::net::{ConnId, Outbox};
use crate::sim::SimTime;
use crate::truth::StringPool;

/// `BasePlayer.DeathBlow`: the last hit's initiator, weapon prefab and bone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeathBlow {
    pub initiator: Option<Entity>,
    pub weapon_prefab: Option<u32>,
    pub hit_bone: u32,
}

impl DeathBlow {
    /// port: BasePlayer.DeathBlow.From — `None` for no hit.
    #[crate::probe::hit]
    pub fn from(world: &World, info: Option<&HitInfo>) -> Option<Self> {
        let info = info?;
        Some(Self {
            initiator: info.initiator,
            weapon_prefab: info
                .weapon
                .and_then(|w| world.get::<Networkable>(w).map(|n| n.prefab_id)),
            hit_bone: info.hit_bone,
        })
    }
}

/// The wounding variables of `BasePlayer` (sim seconds where vanilla keeps times).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wounding {
    pub duration: f32,
    /// `lastWoundedStartTime`, on `realtimeSinceStartup` (`None` = `NegativeInfinity`).
    pub started: Option<f32>,
    pub by_fall: bool,
    pub healing_while_crawling: f32,
    /// The pending `WoundingTick` invoke.
    pub next_tick: Option<f32>,
}

#[derive(Component, Debug, Clone, Default)]
pub struct CombatState {
    pub last_attacker: Option<Entity>,
    /// `lastDamage` (`DamageType`).
    pub last_damage: usize,
    pub last_dealt_damage: Option<f32>,
    pub last_dealt_damage_to: Option<Entity>,
    /// `LastAttackedDir` (set on an attack with an attacker); `None` is vanilla's zero vector.
    pub last_attacked_dir: Option<rsf_physics::Vec3>,
    /// A non-player's `unHostileTime`, realtime (`sim::realtime`; players': `UnHostile`).
    pub un_hostile: f32,
    pub wounding: Wounding,
    /// `nextRespawnTime`.
    pub next_respawn: f32,
    /// `nextSuicideTime`.
    pub next_suicide: f32,
    pub cached_non_suicide_hit: Option<DeathBlow>,
    /// `cachedOverrideDeathInfo`: what the next logged death starts from.
    pub override_death_info: Option<PlayerLifeStoryDeathInfo>,
    /// `previousLifeStory` as it was saved at `LifeStoryEnd`.
    pub previous_life: Option<PlayerLifeStory>,
    /// A player's `lastNotifyFrame` (non-players keep theirs in `Combat`).
    pub last_notify_frame: u64,
}

/// `CombatState.last_attacked_dir` for `LastAttackedDir = v`.
pub fn attacked_dir(v: rsf_physics::Vec3) -> Option<rsf_physics::Vec3> {
    (v != rsf_physics::Vec3::ZERO).then_some(v)
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "<LastAttackedDir>k__BackingField",
        read: |w, e| {
            w.get::<crate::entity::Networkable>(e)?;
            let d = w.get::<CombatState>(e).and_then(|s| s.last_attacked_dir).unwrap_or(rsf_physics::Vec3::ZERO);
            Some(crate::vector::Leaf::to_v(&d, w))
        },
        set: Some(|w, e, v| {
            w.get::<crate::entity::Networkable>(e).ok_or("no Networkable")?;
            let d: rsf_physics::Vec3 = crate::vector::Leaf::from_json(v, w)?;
            state(w, e).last_attacked_dir = attacked_dir(d);
            Ok(())
        }),
    }
}

/// The state of `e`, created on first use.
pub fn state(world: &mut World, e: Entity) -> Mut<'_, CombatState> {
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(CombatState::default());
    ent.into_mut::<CombatState>()
        .unwrap_or_else(|| unreachable!("inserted if new"))
}

/// port: BaseCombatEntity.Health — a player's or a combat entity's.
#[crate::probe::hit]
pub fn health(world: &World, e: Entity) -> f32 {
    match world.get::<Player>(e) {
        Some(p) => p.health,
        None => world.get::<Combat>(e).map_or(0.0, |c| c.health),
    }
}

/// `BasePlayer.StartMaxHealth` (no `Max_Health` modifiers).
pub const PLAYER_MAX_HEALTH: f32 = 100.0;

/// port: BaseCombatEntity.health (setter) — clamped to `[0, MaxHealth]`; on a change
/// `OnHealthChanged` (a player's life story and metabolism). Non-players clamp at 0 only:
/// their max is the grade's / start health, which they never exceed here.
#[crate::probe::hit]
pub fn set_any_health(world: &mut World, e: Entity, value: f32) {
    let max = super::max_health::max_health(world, e);
    let Some(mut p) = world.get_mut::<Player>(e) else {
        set_health(world, e, value.max(0.0));
        return;
    };
    let old = p.health;
    p.health = value.mono_clamp(0.0, max);
    let new = p.health;
    if new == old || crate::plugins::hooks::player_health_change(world, e, old, new) {
        return;
    }
    let Some(mut p) = world.get_mut::<Player>(e) else { return };
    if let Some(story) = p.life_story.as_mut() {
        if old > new {
            story.total_damage_taken += old - new;
        } else {
            story.total_healing += new - old;
        }
    }
    if let Some(mut m) = world.get_mut::<Metabolism>(e) {
        m.dirty = true;
    }
}

pub fn is_dead(world: &World, e: Entity) -> bool {
    match world.get::<Player>(e) {
        Some(p) => p.lifestate == life::DEAD,
        None => world.get::<Combat>(e).is_none_or(|c| c.dead),
    }
}

/// port: BaseCombatEntity.MarkHostileFor — `unHostileTime` extended to `realtime + duration`; a
/// player's is [`mark_hostile_for_player`].
#[crate::probe::hit]
pub fn mark_hostile_for(world: &mut World, e: Entity, duration: f32) {
    if crate::plugins::interact_hooks::mark_hostile(world, e, duration) {
        return;
    }
    if state_userid(world, e).is_some() {
        return mark_hostile_for_player(world, e, duration);
    }
    let until = un_hostile(world, e);
    let b = crate::sim::realtime(world) + duration;
    state(world, e).un_hostile = until.max(b);
}

/// port: BasePlayer.MarkHostileFor — the hostility window extended to `duration` and told to the
/// player (`SetHostileLength`); no safe zones or hostile pauses exist here.
#[crate::probe::hit]
pub fn mark_hostile_for_player(world: &mut World, e: Entity, duration: f32) {
    let until = un_hostile(world, e);
    let Some(userid) = state_userid(world, e) else {
        return;
    };
    let now = world.resource::<SimTime>().seconds();
    let conn = world.get::<Player>(e).and_then(|p| p.owner);
    let duration = duration.max(until - now).max(0.0);
    world.get_resource_or_insert_with(UnHostile::default).0.insert(userid, now + duration);
    send_hostile_length(world, e, conn, duration);
}

/// port: BaseCombatEntity.IsHostile
/// port: BasePlayer.IsHostile
#[crate::probe::hit]
pub fn is_hostile(world: &World, e: Entity) -> bool {
    let now = match state_userid(world, e) {
        Some(_) => world.resource::<SimTime>().seconds(),
        None => crate::sim::realtime(world),
    };
    un_hostile(world, e) > now
}

/// A player's `State.unHostileTimestamp` (sim seconds stand in for `TimeEx.currentTimestamp`'s
/// wall clock) per userid: PlayerState outlives the player entity (a rejoin after death is a new player).
#[derive(Resource, Debug, Default)]
pub struct UnHostile(std::collections::HashMap<u64, f32>);

/// `unHostileTime` / `State.unHostileTimestamp`: ours, or a replay's pinned pre-recording one.
fn un_hostile(world: &World, e: Entity) -> f32 {
    let Some(userid) = state_userid(world, e) else {
        return world.get::<CombatState>(e).map_or(0.0, |s| s.un_hostile);
    };
    let own = world.get_resource::<UnHostile>().and_then(|u| u.0.get(&userid).copied()).unwrap_or(0.0);
    super::pins::hostile_before(world, userid).map_or(own, |p| own.max(p))
}

/// The `PlayerState` key of a `BasePlayer`: a player's userid, or a restored NPC's saved one.
fn state_userid(world: &World, e: Entity) -> Option<u64> {
    if let Some(p) = world.get::<Player>(e) {
        return Some(p.userid);
    }
    world
        .get::<crate::entity::saved::Restored>(e)
        .filter(|_| crate::npc::is(world, e))
        .and_then(|r| r.0.base_player.as_deref())
        .map(|bp| bp.userid)
}

fn send_hostile_length(world: &mut World, e: Entity, conn: Option<ConnId>, duration: f32) {
    let (Some(conn), Some(id)) = (conn, world.get::<Networkable>(e).map(|n| n.id)) else {
        return;
    };
    let name = world.resource::<StringPool>().get("SetHostileLength");
    let args = duration.to_le_bytes().to_vec();
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// port: BasePlayer.EnterGame's `SetHostileLength(unHostileTimestamp − now)` while still hostile
/// (a respawn or reconnect keeps the window).
#[crate::probe::hit]
pub fn send_hostile_on_enter_game(world: &mut World, e: Entity) {
    let left = un_hostile(world, e) - world.resource::<SimTime>().seconds();
    if left > 0.0 {
        let conn = world.get::<Player>(e).and_then(|p| p.owner);
        send_hostile_length(world, e, conn, left);
    }
}

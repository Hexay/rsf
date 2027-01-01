//! PatrolHelicopterAI's target list: players within 150 m (the player grid's cells) holding a
//! threat, seen from 6 m under the heli; a line-of-sight check each second, dropped after 6 s
//! unseen or dead. No danger/no-go zones (fed by player damage), safe zones or deep sea here, so
//! their branches only make vanilla's `CanStrafe`/`CanUseNapalm` draws.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::flight::{UP, distance};
use super::{PatrolHeli, State, realtime};
use crate::entity::player::{Player, flags};
use crate::math::unity;

/// `PatrolHelicopterAI.PlayerVisible`'s trace.
const VIS_MASK: i32 = 1_218_652_417;
const STRAFE: &str = "PatrolHelicopterAI.CanStrafe";
const NAPALM: &str = "PatrolHelicopterAI.CanUseNapalm";
const TARGETS: &str = "PatrolHelicopterAI.UpdateTargetList";

/// `PatrolHelicopterAI.targetinfo`
#[derive(Debug, Clone, Copy)]
pub struct TargetInfo {
    pub ply: Entity,
    pub last_seen: f32,
    pub visible_for: f32,
    pub next_los: f32,
}

impl TargetInfo {
    fn since_seen(&self, now: f32) -> f32 {
        now - self.last_seen
    }

    /// `IsVisible`
    pub fn visible(&self, now: f32) -> bool {
        self.since_seen(now) < 1.5
    }
}

/// The hit's entity (`collider.gameObject.ToBaseEntity()`).
pub fn hit_entity(world: &World, h: &rsf_physics::Hit) -> Option<Entity> {
    (h.owner != 0).then(|| world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(h.owner)).copied()).flatten()
}

/// `GamePhysics.Trace(new Ray(from, dir), 0, out hit, max, mask)`
pub fn trace(world: &World, from: PVec3, dir: PVec3, max: f32, mask: i32) -> Option<rsf_physics::Hit> {
    world.get_resource::<crate::physics::Physics>()?.game().trace(from, dir, 0.0, max, mask, None)
}

/// `BaseNetworkable.IsValid` / Unity's null check on a destroyed entity.
pub fn live(world: &World, e: Entity) -> bool {
    world.get::<crate::entity::Networkable>(e).is_some()
}

/// port: PatrolHelicopterAI.PlayerVisible
#[crate::probe::hit]
pub fn player_visible(world: &mut World, e: Entity, h: &PatrolHeli, ply: Entity) -> bool {
    if let Some(answer) = crate::plugins::interact_hooks::answer(world, rsf_plugins::Hook::CanHelicopterTarget, e, ply) {
        return answer;
    }
    let eyes = crate::entity::bounds::eyes_position(world, ply);
    let ocean = rsf_physics::water::OCEAN_LEVEL;
    let cutoff = world.resource::<super::data::HeliData>().params.ocean_depth_target_cutoff;
    if eyes.y < ocean && (ocean - eyes.y).abs() > cutoff {
        return false;
    }
    if crate::metabolism::sun::is_night(world) && distance(eyes, h.interest_zone_origin) > 40.0 {
        return false;
    }
    let from = h.pos - UP * 6.0;
    let num = distance(eyes, from);
    let dir = unity::normalized_v(eyes - from);
    trace(world, from + dir * 5.0, dir, num * 1.1, VIS_MASK).is_some_and(|hit| hit_entity(world, &hit) == Some(ply))
}

/// port: PatrolHelicopterAI.CanInterruptState
#[crate::probe::hit]
pub fn can_interrupt_state(h: &PatrolHeli) -> bool {
    matches!(h.state, State::Idle | State::Move | State::Patrol)
}

/// port: PatrolHelicopterAI.CanStrafe — draws on every call.
#[crate::probe::hit]
pub fn can_strafe(world: &mut World, e: Entity, h: &PatrolHeli) -> bool {
    if let Some(answer) = crate::plugins::interact_hooks::answer_one(world, rsf_plugins::Hook::CanHelicopterStrafe, e) {
        return answer;
    }
    let since = realtime(world) - h.last_strafe_time;
    since >= crate::rand::range(world, STRAFE, 15.0, 25.0) && can_interrupt_state(h)
}

/// port: PatrolHelicopterAI.CanUseNapalm — draws on every call.
#[crate::probe::hit]
pub fn can_use_napalm(world: &mut World, e: Entity, h: &PatrolHeli) -> bool {
    if let Some(answer) = crate::plugins::interact_hooks::answer_one(world, rsf_plugins::Hook::CanHelicopterUseNapalm, e) {
        return answer;
    }
    let since = realtime(world) - h.last_napalm_time;
    since >= crate::rand::range(world, NAPALM, 25.0, 35.0)
}

/// port: PatrolHelicopterAI.IsAlive
#[crate::probe::hit]
pub fn is_alive(h: &PatrolHeli) -> bool {
    !h.is_dead && h.state != State::Death
}

/// port: PatrolHelicopterAI.UpdateTargetLineOfSightTime
#[crate::probe::hit]
fn update_los(world: &mut World, e: Entity, h: &mut PatrolHeli, i: usize) {
    let now = realtime(world);
    if now <= h.targets[i].next_los {
        return;
    }
    h.targets[i].next_los = now + 1.0;
    if player_visible(world, e, h, h.targets[i].ply) {
        h.targets[i].last_seen = now;
        h.targets[i].visible_for += 1.0;
    } else {
        h.targets[i].visible_for = 0.0;
    }
}

fn remove_target(h: &mut PatrolHeli, i: usize) {
    h.targets.remove(i);
}

/// port: PatrolHelicopterAI.IsAlreadyInTargets (`_targetSet` mirrors the target list)
#[crate::probe::hit]
fn is_already_in_targets(h: &PatrolHeli, ply: Entity) -> bool {
    h.targets.iter().any(|t| t.ply == ply)
}

/// port: PatrolHelicopterAI.TryAddTarget
#[crate::probe::hit]
pub fn try_add(world: &World, h: &mut PatrolHeli, ply: Entity) -> bool {
    if is_already_in_targets(h, ply) {
        return false;
    }
    h.targets.push(TargetInfo { ply, last_seen: f32::INFINITY, visible_for: 0.0, next_los: realtime(world) + 1.5 });
    true
}

fn pos(world: &World, e: Entity) -> PVec3 {
    crate::entity::bounds::position(world, e).unwrap_or_default()
}

/// port: DeepSeaManager.IsInsideDeepSea(Vector3) — the static `DeepSeaBounds` (centre
/// (−5900, 0, 0), 4000 m a side).
#[crate::probe::hit]
pub fn in_deep_sea(p: PVec3) -> bool {
    let inside = |v: f32, c: f32| (c - 2000.0..=c + 2000.0).contains(&v);
    inside(p.x, -5900.0) && inside(p.y, 0.0) && inside(p.z, 0.0)
}

/// A target the list drops or never takes: in a no-go zone or the deep sea, or ignored.
fn excluded(world: &World, h: &PatrolHeli, ply: Entity) -> bool {
    if crate::npc::ignored::all_players(world) || crate::npc::ignored::contains(world, ply) {
        return true;
    }
    let p = pos(world, ply);
    super::zones::in_no_go(h, p) || in_deep_sea(p)
}

/// port: PatrolHelicopterAI.UpdateTargetList — a gun's target lost for 6 s, else the target in the
/// highest-scoring danger zone, may start a strafe.
#[crate::probe::hit]
pub fn update_target_list(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    let mut strafe = None;
    let mut zone_pick: Option<(Entity, f32)> = None;
    for i in (0..h.targets.len()).rev() {
        let ply = h.targets[i].ply;
        if !live(world, ply) || excluded(world, h, ply) {
            remove_target(h, i);
            continue;
        }
        update_los(world, e, h, i);
        let dead = crate::combat::state::is_dead(world, ply);
        if h.targets[i].since_seen(realtime(world)) >= 6.0 || dead {
            let roll = crate::rand::range(world, TARGETS, 0.0, 1.0) >= 0.0;
            let gun_target = h.guns.iter().any(|g| g.target == Some(ply));
            if (can_strafe(world, e, h) || can_use_napalm(world, e, h)) && is_alive(h) && strafe.is_none() && !dead && gun_target && roll {
                let napalm = !super::strafe::valid_rocket_target(world, e, ply) || crate::rand::range(world, TARGETS, 0.0, 1.0) > 0.75;
                strafe = Some((ply, napalm));
            }
            remove_target(h, i);
            for g in h.guns.iter_mut().filter(|g| g.target == Some(ply)) {
                g.target = None;
            }
        }
        if strafe.is_none() && (can_strafe(world, e, h) || can_use_napalm(world, e, h)) && is_alive(h) {
            let now = f64::from(realtime(world));
            let due = now - f64::from(h.last_napalm_time) > 20.0 || now - f64::from(h.last_strafe_time) > 15.0;
            let zone = super::zones::in_danger(h, pos(world, ply)).filter(|_| due);
            if let Some(z) = zone.filter(|z| z.score > zone_pick.map_or(0.0, |p| p.1)) {
                zone_pick = Some((ply, z.score));
            }
        }
    }
    if let Some((ply, _)) = zone_pick.filter(|_| strafe.is_none()) {
        let napalm = !super::strafe::valid_rocket_target(world, e, ply) || crate::rand::range(world, TARGETS, 0.0, 1.0) > 0.75;
        strafe = Some((ply, napalm));
    }
    add_new_targets(world, e, h);
    if let Some((ply, napalm)) = strafe.filter(|_| !h.is_retiring && !h.is_dead) {
        super::states::exit_current_state(world, h);
        super::strafe::strafe_enter(world, e, h, ply, napalm);
    }
}

/// port: PatrolHelicopterAI.AddNewTargetsToList
#[crate::probe::hit]
fn add_new_targets(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    for ply in crate::entity::player_grid::players_in_grid(world, h.pos, 150.0) {
        let safe = crate::world::safe_zone_trigger::in_safe_zone(world, ply);
        if safe || excluded(world, h, ply) || is_already_in_targets(h, ply) || threat_level(world, ply) <= 0.5 || !player_visible(world, e, h, ply) {
            continue;
        }
        try_add(world, h, ply);
    }
}

/// `BasePlayer.cachedThreatLevel` and its `lastUpdateTime` (realtime).
#[derive(Component, Debug, Clone, Copy)]
pub struct ThreatCache {
    pub last_update: f32,
    pub level: f32,
}

impl Default for ThreatCache {
    fn default() -> Self {
        Self { last_update: f32::NEG_INFINITY, level: 0.0 }
    }
}

crate::default_fields!(ThreatCache, Player {
    "lastUpdateTime" => |h| h.last_update;
    "cachedThreatLevel" => |h| h.level;
});

/// port: BasePlayer.GetThreatLevel (EnsureUpdated: recomputed every 30 s) — 1 for more than two
/// worn items, 2 for a belt projectile weapon that isn't a bow; 0 asleep.
#[crate::probe::hit]
pub fn threat_level(world: &mut World, ply: Entity) -> f32 {
    let now = realtime(world);
    let cache = world.get::<ThreatCache>(ply).copied().unwrap_or_default();
    if now - cache.last_update < 30.0 {
        return cache.level;
    }
    let mut level = 0.0;
    let asleep = world.get::<Player>(ply).is_none_or(|p| p.has(flags::SLEEPING));
    if let (false, Some(inv)) = (asleep, world.get::<crate::entity::inventory::PlayerInventory>(ply)) {
        let [_, belt, wear] = &inv.containers.0;
        if wear.items.len() > 2 {
            level += 1.0;
        }
        let gun = belt.items.iter().any(|i| {
            let held = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(i.held_entity)).copied();
            let chain = held.and_then(|e| world.get::<crate::entity::Networkable>(e)).and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id));
            chain.is_some_and(|p| p.is("BaseProjectile") && !p.is("BowWeapon"))
        });
        if gun {
            level += 2.0;
        }
    }
    world.entity_mut(ply).insert(ThreatCache { last_update: now, level });
    level
}

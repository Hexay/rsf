//! `AutoTurret.TargetScan` as `NPCAutoTurret` runs it (always online, peacekeeper, no
//! interference, no auth list), `SetTarget` and `ObjectVisible`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::geom::{self, Rig};
use super::scan_clock::Recorded;
use super::Sentry;
use crate::clocks::pins::Turret;
use crate::combat::state::{is_dead, is_hostile};
use crate::deployable::ctx;
use crate::entity::bounds::{center_point, eyes_position, position};
use crate::entity::player::{Player, flags};
use crate::entity::trigger_port::prefab_layers;
use crate::entity::{NetIndex, NetId};
use crate::math::unity;
use crate::physics::Physics;

pub const TARGET_ACQUIRED: &str = "assets/prefabs/npc/autoturret/effects/targetacquired.prefab";
pub const TARGET_LOST: &str = "assets/prefabs/npc/autoturret/effects/targetlost.prefab";
/// `ConVar.Sentry.scantimer`.
pub const SCAN_TIMER: f32 = 1.0;
pub const VISIBILITY_OFFSETS: [f32; 3] = [0.0, 0.15, -0.15];
const BLOCK_EYE: i32 = 136_314_880;
const SOLID: i32 = rsf_physics::layers::mask::SOLID;

/// port: AutoTurret.AimOffset — TODO(exact): a blocking player's shield (its world position).
#[crate::probe::hit]
pub fn aim_offset(world: &World, t: Entity) -> Vec3 {
    let Some(p) = world.get::<Player>(t) else {
        // an NPC is a BasePlayer: its eyes (never asleep or wounded here)
        return if crate::npc::is(world, t) { eyes_position(world, t) } else { center_point(world, t) };
    };
    let at = position(world, t).unwrap_or_default();
    if p.has(flags::SLEEPING) {
        at + v3(0.0, 0.1, 0.0)
    } else if p.has(crate::combat::wounded::WOUNDED) {
        at + v3(0.0, 0.25, 0.0)
    } else {
        eyes_position(world, t)
    }
}

/// `NPCAutoTurret.sleeperhostiledelay`.
pub fn sleeper_hostile_delay(world: &World) -> f32 {
    crate::conn::convars::float(world, "npcautoturret.sleeperhostiledelay", 1200.0)
}

/// port: NPCAutoTurret.IsEntityHostile — `useSleeperHostile` always on (every sentry prefab's).
#[crate::probe::hit]
pub(crate) fn is_entity_hostile(world: &World, _turret: Entity, ent: Entity) -> bool {
    let asleep_for = world.get::<Player>(ent).filter(|p| p.has(flags::SLEEPING)).map(|_| crate::entity::sleep_time::seconds_sleeping(world, ent));
    hostile_for(world, ent, asleep_for)
}

/// [`is_entity_hostile`] with `asleep_for` the sleeper's `secondsSleeping` on the caller's clock.
pub(crate) fn hostile_for(world: &World, e: Entity, asleep_for: Option<f32>) -> bool {
    if crate::npc::is_scarecrow(world, e) {
        return true;
    }
    if crate::npc::is(world, e) {
        return !["ScientistNPC", "BanditGuard", "NPCShopKeeper"].iter().any(|c| ctx::is(world, e, c));
    }
    asleep_for.is_some_and(|s| s >= sleeper_hostile_delay(world)) || is_hostile(world, e)
}

/// port: NPCAutoTurret.Ignore — by class only (`player is ScientistNPC || player is BanditGuard`).
#[crate::probe::hit]
pub(crate) fn ignore(world: &World, _turret: Entity, player: Entity) -> bool {
    ctx::is(world, player, "ScientistNPC") || ctx::is(world, player, "BanditGuard")
}

/// `as BasePlayer`: a player or a player-type NPC.
pub fn base_player(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_some() || crate::npc::is(world, e) || ctx::is(world, e, "BasePlayer")
}

/// port: AutoTurret.ShouldTarget — never a turret, horse or livestock.
/// TODO(exact): an authed owner's BasePet and the Drone rules (neither is ported here).
#[crate::probe::hit]
pub fn should_target(world: &World, _turret: Entity, targ: Entity) -> bool {
    !["AutoTurret", "RidableHorse", "LivestockAnimal"].iter().any(|c| ctx::is(world, targ, c))
}

pub fn alive(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_ok() && !is_dead(world, e)
}

/// port: AutoTurret.HasTarget
#[crate::probe::hit]
pub fn has_target(world: &World, s: &Sentry) -> bool {
    s.target.is_some_and(|t| alive(world, t))
}

/// port: AutoTurret.SetTarget — no IO outputs on the sentries.
#[crate::probe::hit(vector = skip("replay stand-in: autoturret::scan owns the vectors"))]
pub fn set_target(world: &mut World, e: Entity, s: &mut Sentry, new: Option<Entity>, real: f64, aim: Option<Vec3>) {
    let _p = crate::probe::call(world, "AutoTurret.SetTarget", |w| crate::autoturret::probe_sites::set_target(w, e, aim, s.target, new, !s.hidden));
    if crate::plugins::action_hooks::turret_target(world, e, new) {
        return;
    }
    if new != s.target {
        let path = if new.is_none() { TARGET_LOST } else { TARGET_ACQUIRED };
        let at = position(world, e).unwrap_or_default();
        crate::combat::effects::run_at(world, path, at, Vec3::UP, 0);
        s.next_shot += 0.1;
        s.clock.set_dirty(None);
    }
    s.target = new;
    match new {
        None => {
            s.hidden = true;
            s.next_vis = 0.0;
        }
        Some(t) => on_target_seen(world, s, t, real),
    }
}

pub fn on_target_seen(world: &World, s: &mut Sentry, t: Entity, real: f64) {
    s.seen = real;
    s.last_offset = aim_offset(world, t);
}

/// port: BaseEntity.ShouldBlockProjectiles (BuildingBlock: not twigs; BaseLadder: never) — a
/// hit with no entity blocks.
#[crate::probe::hit]
pub fn blocks_projectiles(world: &World, hit: Option<Entity>) -> bool {
    let Some(e) = hit else { return true };
    if let Some(b) = world.get::<crate::building::block::Block>(e) {
        return b.grade != crate::building::defs::grade::TWIGS;
    }
    !ctx::is(world, e, "BaseLadder")
}

fn owner(world: &World, h: &rsf_physics::Hit) -> Option<Entity> {
    (h.owner != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(h.owner)).copied()).flatten()
}

/// Every hit of `GamePhysics.TraceAll` (unordered, then sorted by distance).
pub fn trace_all(world: &World, from: Vec3, dir: Vec3, len: f32, mask: i32) -> Vec<(rsf_physics::Hit, Option<Entity>)> {
    trace_all_r(world, from, dir, 0.0, len, mask)
}

/// `GamePhysics.TraceAll` with a radius (a sphere sweep when > 0).
pub fn trace_all_r(world: &World, from: Vec3, dir: Vec3, radius: f32, len: f32, mask: i32) -> Vec<(rsf_physics::Hit, Option<Entity>)> {
    let mut hits = Vec::new();
    world.resource::<Physics>().game().trace_all_unordered(from, dir, radius, len, mask, None, &mut hits);
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    hits.into_iter().map(|h| { let o = owner(world, &h); (h, o) }).collect()
}

/// CanBeTargeted's `true` keeps `peek` (vanilla returns before setting peekIndex).
pub fn object_visible(world: &mut World, e: Entity, rig: &Rig, gun: rsf_physics::Quat, obj: Entity, peek: usize) -> Option<usize> {
    if let Some(answer) = crate::plugins::interact_hooks::answer(world, rsf_plugins::Hook::CanBeTargeted, obj, e) {
        return answer.then_some(peek);
    }
    object_visible_from(world, e, geom::eye(world, e, rig, gun), rig.sight_range, obj)
}

/// port: AutoTurret.ObjectVisible — from `eye` (`eyePos.position`); `Some(peekIndex)` when seen.
#[crate::probe::hit(vector = skip("replay stand-in: autoturret::scan owns the vectors"))]
pub fn object_visible_from(world: &World, e: Entity, eye: Vec3, sight_range: f32, obj: Entity) -> Option<usize> {
    // GamePhysics.CheckSphere's UseGlobal: triggers count
    if world.resource::<Physics>().game().check_sphere_global(eye, 0.1, BLOCK_EYE) {
        return None;
    }
    let at = aim_offset(world, obj);
    let dist = unity::magnitude(at - eye);
    let side = unity::normalized_v(at - eye).cross(Vec3::UP);
    if dist > sight_range {
        return None;
    }
    let rays = if base_player(world, obj) { 3 } else { 1 };
    for (i, off) in VISIBILITY_OFFSETS.iter().enumerate().take(rays) {
        let dir = unity::normalized_v(at + side * *off - eye);
        for (_, hit) in trace_all(world, eye, dir, dist * 1.1, SOLID) {
            if hit.is_some_and(|h| h == e || (h != obj && base_player(world, h))) {
                continue;
            }
            if hit == Some(obj) {
                return Some(i);
            }
            if blocks_projectiles(world, hit) {
                break;
            }
        }
    }
    None
}

/// The `TargetTrigger`'s contents: combat entities with a collider on its layers in the sphere;
/// `None` for a prefab whose `targetTrigger` is null (no trigger: TargetScan's `targetTrigger != null`).
pub fn trigger_contents(world: &World, e: Entity, radius: f32, cache: &mut rsf_physics::OwnersCache) -> Option<Vec<Entity>> {
    let layers = prefab_layers(world, e, "targetTrigger")?;
    let at = position(world, e).unwrap_or_default();
    let ids = [world.component_id::<Player>(), world.component_id::<crate::combat::hurt::Combat>()];
    let found = crate::weapons::explosive::radius::vis_entities_cached(world, at, radius, layers, cache);
    Some(found.into_iter().filter(|&t| t != e && world.get_entity(t).is_ok_and(|r| ids.iter().flatten().any(|&id| r.contains_id(id)))).collect())
}

/// `OnEntityEnterTrigger`'s `authDirty`: a player or an NPC (`BasePlayer`) is new in the trigger.
pub fn entered(world: &World, before: &[Entity], inside: &[Entity]) -> bool {
    inside.iter().any(|t| !before.contains(t) && base_player(world, *t))
}

/// port: AutoTurret.TargetScan — `asleep_for` gives each sleeper's `secondsSleeping`.
#[crate::probe::hit(vector = skip("replay stand-in: autoturret::scan owns the vectors"))]
pub fn target_scan(world: &mut World, e: Entity, rig: &Rig, st: &mut Turret, s: &mut Sentry, (now, rec): (f32, Recorded), asleep_for: &dyn Fn(&World, Entity) -> Option<f32>) {
    s.clock.look(rec, now);
    let real = rec.real(now);
    if let Some(t) = s.target {
        let why = if !alive(world, t) {
            "dead"
        } else if real - s.seen > 3.0 && real - s.damaged > 3.0 {
            "unseen"
        } else if unity::magnitude(position(world, e).unwrap_or_default() - position(world, t).unwrap_or_default()) > rig.sight_range {
            "out of range"
        } else if !hostile_for(world, t, asleep_for(world, t)) {
            "not hostile"
        } else {
            ""
        };
        if !why.is_empty() {
            tracing::debug!("sentry {e:?}: target {t:?} lost ({why})");
            set_target(world, e, s, None, real, Some(st.aim));
        }
    }
    let step = crate::clocks::fixed::fixed_time(world);
    let new_step = s.clock.new_step(step);
    if let Some(recorded) = &s.recorded {
        s.inside = recorded.entities(world);
    } else if new_step
        && let Some(overlap) = trigger_contents(world, e, rig.sight_range, &mut s.contents)
    {
        let inside = crate::plugins::trigger_hooks::admit(world, crate::plugins::trigger_hooks::TriggerKind::Target, e, &s.inside, &mut s.refused, overlap);
        if entered(world, &s.inside, &inside) {
            s.clock.set_dirty(Some(step));
        }
        s.inside = inside;
    }
    if has_target(world, s) || st.aim == Vec3::UP {
        return;
    }
    let occupied = s.recorded.as_ref().map_or(!s.inside.is_empty(), |c| !c.is_empty());
    let Some(now) = s.clock.scan(rec, occupied) else { return };
    tracing::debug!("sentry {e:?}: scan at {now} of {:?}", s.inside);
    for t in s.inside.clone() {
        if base_player(world, t) && ignore(world, e, t) {
            continue;
        }
        if hostile_for(world, t, asleep_for(world, t)) && alive(world, t) && should_target(world, e, t) && object_visible(world, e, rig, s.gun(world, e, rig, st.aim), t, s.peek).is_some() {
            tracing::debug!("sentry {e:?}: target {t:?} ({})", crate::deployable::ctx::net_id(world, t));
            set_target(world, e, s, Some(t), rec.real(now), Some(st.aim));
            break;
        }
    }
    if s.target.is_none() {
        s.next_shot = now + 1.0;
    }
}

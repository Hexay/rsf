//! A turret's targeting: `TargetScan` (its scan-list job), `SetTarget`, `OnAttacked`, with
//! `NPCAutoTurret`'s overrides for the live sentries (`!Brain::player`; on replays they are
//! `clocks::sentry`'s). `ObjectVisible`, `AimOffset` and the trigger contents are shared with
//! `clocks::sentry::scan`. A player turret's `targetVisible` and `authDirty` live on its rsf-io
//! node; a sentry has none, so they live on the brain.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{Brain, aim, realtime};
use crate::clocks::sentry::geom;
use crate::clocks::sentry::scan::{SCAN_TIMER, alive, base_player, object_visible_from, should_target, trigger_contents};
use crate::combat::hit::HitInfo;
use crate::deployable::ctx;
use crate::entity::bounds::position;
use crate::entity::player::Player;
use crate::io::{IoState, node_id, with_io};
use crate::math::unity;

/// `sightRange` without a rig (`geom::rig` reads the prefab's).
pub const SIGHT_RANGE: f32 = 30.0;
/// `SetTarget`'s `nextShotTime += 0.1f` (a float literal widened to double).
const RETARGET_DELAY: f64 = 0.1f32 as f64;

fn node<R>(world: &World, e: Entity, f: impl FnOnce(&rsf_io::kind::Turret) -> R) -> Option<R> {
    let id = node_id(world, e)?;
    match &world.resource::<IoState>().io.nodes.get(&id)?.kind {
        Kind::AutoTurret(t) => Some(f(t)),
        _ => None,
    }
}

/// A plain field write on the node (no IO update follows); `false`: no turret node.
fn node_mut(world: &mut World, e: Entity, f: impl FnOnce(&mut rsf_io::kind::Turret)) -> bool {
    let Some(id) = node_id(world, e) else { return false };
    match world.resource_mut::<IoState>().io.nodes.get_mut(&id).map(|n| &mut n.kind) {
        Some(Kind::AutoTurret(t)) => {
            f(t);
            true
        }
        _ => false,
    }
}

pub fn target_visible(world: &World, e: Entity, b: &Brain) -> bool {
    node(world, e, |t| t.target_visible).unwrap_or(b.target_visible)
}

pub fn set_target_visible(world: &mut World, e: Entity, b: &mut Brain, v: bool) {
    if !node_mut(world, e, |t| t.target_visible = v) {
        b.target_visible = v;
    }
}

pub(super) fn auth_dirty(world: &World, e: Entity, b: &Brain) -> bool {
    node(world, e, |t| t.auth_dirty).unwrap_or(b.auth_dirty)
}

pub(super) fn set_auth_dirty(world: &mut World, e: Entity, b: &mut Brain, v: bool) {
    if !node_mut(world, e, |t| t.auth_dirty = v) {
        b.auth_dirty = v;
    }
}

/// `sightRange`: the sentry prefab's, else the player turret's.
pub fn sight_range(world: &World, e: Entity) -> f32 {
    geom::rig(world, e).map_or(SIGHT_RANGE, |r| r.sight_range)
}

/// port: AutoTurret.IsOnline (`IsOn`)
#[crate::probe::hit]
pub fn is_online(world: &World, e: Entity) -> bool {
    ctx::flags(world, e) & rsf_io::graph::ON != 0
}

/// port: AutoTurret.HasInterference (`ShouldApplyInterference`: false on `NPCAutoTurret`)
/// inlines: NPCAutoTurret.ShouldApplyInterference
#[crate::probe::hit]
pub fn has_interference(world: &World, e: Entity) -> bool {
    !ctx::is(world, e, "NPCAutoTurret") && ctx::flags(world, e) & rsf_io::graph::ON_FIRE != 0
}

/// port: AutoTurret.PeacekeeperMode
/// inlines: BaseEntity.HasFlag
#[crate::probe::hit]
pub fn peacekeeper(world: &World, e: Entity) -> bool {
    ctx::flags(world, e) & rsf_io::graph::RESERVED1 != 0
}

/// port: AutoTurret.HasTarget
#[crate::probe::hit]
pub fn has_target(world: &World, b: &Brain) -> bool {
    b.target.is_some_and(|t| alive(world, t))
}

/// rsf-io's `SetTarget(null)` (power off) cleared the target: the brain lets go too.
fn sync(world: &World, e: Entity, b: &mut Brain) {
    if b.target.is_some() && node(world, e, |t| !t.has_target).unwrap_or(false) {
        b.target = None;
        b.next_shot += RETARGET_DELAY;
        b.next_vis = 0.0;
    }
}

/// port: AutoTurret.SetTarget
#[crate::probe::hit(vector = super::vector::set_target)]
pub fn set_target(world: &mut World, e: Entity, b: &mut Brain, new: Option<Entity>) {
    let _p = crate::probe::call(world, "AutoTurret.SetTarget", |w| super::probe_sites::set_target(w, e, Some(b.aim_dir), b.target, new, target_visible(w, e, b)));
    if crate::plugins::action_hooks::turret_target(world, e, new) {
        return;
    }
    let changed = new != b.target;
    if changed {
        b.next_shot += RETARGET_DELAY;
    }
    match node_id(world, e).filter(|_| node(world, e, |_| ()).is_some()) {
        Some(id) => with_io(world, |io| rsf_io::turret::set_target(io, id, new.is_some(), changed)),
        // a sentry: no IO node, the same steps on the brain
        None => {
            if changed {
                let path = if new.is_none() { crate::clocks::sentry::scan::TARGET_LOST } else { crate::clocks::sentry::scan::TARGET_ACQUIRED };
                let at = position(world, e).unwrap_or_default();
                crate::combat::effects::run_at(world, path, at, rsf_physics::Vec3::UP, 0);
                b.auth_dirty = true;
            }
            if new.is_none() {
                b.target_visible = false;
            }
        }
    }
    b.target = new;
    match new {
        None => b.next_vis = 0.0,
        Some(t) => on_target_seen(world, b, t, realtime(world)),
    }
}

/// port: AutoTurret.OnTargetSeen
#[crate::probe::hit]
pub fn on_target_seen(world: &World, b: &mut Brain, t: Entity, now: f64) {
    b.last_seen = now;
    b.last_offset = crate::clocks::sentry::scan::aim_offset(world, t);
}

/// port: AutoTurret.ObjectVisible (sets `peekIndex` when seen)
#[crate::probe::hit]
pub fn object_visible(world: &mut World, e: Entity, b: &mut Brain, obj: Entity) -> bool {
    if let Some(answer) = crate::plugins::interact_hooks::answer(world, rsf_plugins::Hook::CanBeTargeted, obj, e) {
        return answer;
    }
    let seen = object_visible_from(world, e, aim::eye_of(world, e, b), sight_range(world, e), obj);
    if let Some(i) = seen {
        b.peek = i;
    }
    seen.is_some()
}

/// port: AutoTurret.IsEntityHostile — no pets. A sentry: `NPCAutoTurret.IsEntityHostile`.
#[crate::probe::hit]
fn is_entity_hostile(world: &World, e: Entity, b: &Brain, t: Entity) -> bool {
    if !b.player {
        return crate::clocks::sentry::scan::is_entity_hostile(world, e, t);
    }
    crate::npc::is_scarecrow(world, t) || crate::combat::state::is_hostile(world, t)
}

/// A player's or a player-type NPC's `userID`.
fn user_id(world: &World, t: Entity) -> Option<u64> {
    let npc = || world.get::<crate::entity::saved::Restored>(t)?.0.base_player.as_ref().map(|b| b.userid);
    world.get::<Player>(t).map(|p| p.userid).or_else(|| crate::npc::is(world, t).then(npc).flatten())
}

/// port: AutoTurret.IsAuthed(BasePlayer) — `IsAuthed(player.userID)`.
#[crate::probe::hit]
fn authed(world: &World, e: Entity, player: Entity) -> bool {
    crate::io::turret::is_authed(world, e, user_id(world, player).unwrap_or(0))
}

/// `TargetTrigger.OnEntityEnterTrigger` for each of `entered` (in contents order).
pub(super) fn on_entered(world: &mut World, e: Entity, b: &mut Brain, entered: &[Entity]) {
    if entered.is_empty() {
        return;
    }
    let mut dirty = false;
    let auth = world.get::<crate::io::turret::TurretAuth>(e).map(|a| a.0.clone()).unwrap_or_default();
    for &t in entered {
        // a player whose userID ours can't name is never authed (0 is no one's)
        let player = base_player(world, t).then(|| user_id(world, t).unwrap_or(0));
        rsf_deploy::turrets::auto::on_entity_enter_trigger(&auth, &mut dirty, player);
    }
    if dirty {
        set_auth_dirty(world, e, b, true);
    }
}

/// port: AutoTurret.InFiringArc (`NPCAutoTurret`: always)
#[crate::probe::hit]
fn in_firing_arc(world: &World, e: Entity, b: &Brain, t: Entity) -> bool {
    !b.player || aim::angle_to(world, e, b, crate::clocks::sentry::scan::aim_offset(world, t)).abs() <= 90.0
}

/// The target is dead, unseen and undamaged 3 s, out of range or (peacekeeper) not hostile.
fn lost(world: &World, e: Entity, b: &Brain, t: Entity, now: f64) -> bool {
    !alive(world, t)
        || (now - b.last_seen > 3.0 && now - b.last_damage > 3.0)
        || unity::magnitude(position(world, e).unwrap_or_default() - position(world, t).unwrap_or_default()) > sight_range(world, e)
        || (peacekeeper(world, e) && !is_entity_hostile(world, e, b, t))
}

/// port: AutoTurret.TargetScan — `Sentry.targetall` off. `OnEntityEnterTrigger` runs here, over
/// the trigger's contents this frame.
#[crate::probe::hit(vector = super::vector::target_scan)]
pub fn target_scan(world: &mut World, e: Entity, b: &mut Brain) {
    sync(world, e, b);
    let now = realtime(world);
    if let Some(t) = b.target
        && lost(world, e, b, t, now)
    {
        set_target(world, e, b, None);
    }
    // a null targetTrigger: no trigger, so no OnEntityEnterTrigger and nothing inside
    if let Some(inside) = super::replay::recorded_contents(world, e, b) {
        b.inside = inside;
    } else if let Some(overlap) = trigger_contents(world, e, sight_range(world, e), &mut b.contents) {
        let inside = crate::plugins::trigger_hooks::admit(world, crate::plugins::trigger_hooks::TriggerKind::Target, e, &b.inside, &mut b.refused, overlap);
        let entered: Vec<Entity> = inside.iter().copied().filter(|t| !b.inside.contains(t)).collect();
        on_entered(world, e, b, &entered);
        b.inside = inside;
    }
    if has_interference(world, e) {
        if has_target(world, b) {
            set_target(world, e, b, None);
        }
        return;
    }
    if has_target(world, b) || !is_online(world, e) || super::is_being_controlled(b) || b.aim_dir == rsf_physics::Vec3::UP {
        return;
    }
    let due = !b.inside.is_empty() && now - b.last_scan >= f64::from(SCAN_TIMER);
    if !auth_dirty(world, e, b) && !due {
        return;
    }
    set_auth_dirty(world, e, b, false);
    b.last_scan = now;
    let pk = peacekeeper(world, e);
    for t in b.inside.clone() {
        if base_player(world, t) && (authed(world, e, t) || (!b.player && crate::clocks::sentry::scan::ignore(world, e, t))) {
            continue;
        }
        if (!pk || is_entity_hostile(world, e, b, t)) && alive(world, t) && should_target(world, e, t) && in_firing_arc(world, e, b, t) && object_visible(world, e, b, t) {
            set_target(world, e, b, Some(t));
            break;
        }
    }
    if pk && b.target.is_none() {
        b.next_shot = f64::from(super::time(world)) + 1.0;
    }
}

/// port: AutoTurret.OnAttacked's retarget: not by a turret, SAM site, gun trap or authed player.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, b: &mut Brain, info: &HitInfo) {
    sync(world, e, b);
    let by = info.initiator.filter(|&i| world.get_entity(i).is_ok());
    let excluded = by.is_some_and(|i| ["AutoTurret", "SamSite", "GunTrap"].iter().any(|c| ctx::is(world, i, c)));
    let open = (is_online(world, e) && !has_target(world, b)) || !target_visible(world, e, b);
    if !open || excluded || by.is_some_and(|i| base_player(world, i) && authed(world, e, i)) {
        return;
    }
    let combat = by.filter(|&i| world.get::<Player>(i).is_some() || world.get::<crate::combat::hurt::Combat>(i).is_some());
    set_target(world, e, b, combat);
    b.last_damage = realtime(world);
}

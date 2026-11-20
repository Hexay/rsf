//! Damage to the heli: `PatrolHelicopter.OnAttacked` and `Hurt` (critical at a hit ≥ health; else
//! the danger zones and the weakspots its hit bone names) and `PatrolHelicopterAI.WasAttacked`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{PatrolHeli, flee, zones};
use crate::combat::hit::HitInfo;
use crate::entity::player::Player;

const WEAK_FX: &str = "PatrolHelicopter.weakspot.Hurt";
const WEAK_DESTROYED: &str = "PatrolHelicopter.weakspot.WeakspotDestroyed";

/// A `PatrolHelicopter.weakspot` (prefab fields, then its health).
#[derive(Debug, Clone, Default)]
pub struct Weakspot {
    pub bones: Vec<String>,
    pub max_health: f32,
    pub health: f32,
    pub fraction: f32,
    pub damaged_fx: String,
    pub destroyed_fx: String,
    pub destroyed: bool,
}

/// The prefab's `weakspots`.
pub fn weakspots(world: &World, e: Entity) -> Vec<Weakspot> {
    let Some(v) = super::super::raw_field(world, e, "weakspots") else { return Vec::new() };
    let s = |w: &serde_json::Value, k: &str| w.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_owned();
    let f = |w: &serde_json::Value, k: &str, d: f32| w.get(k).and_then(serde_json::Value::as_f64).map_or(d, |x| x as f32);
    v.as_array().into_iter().flatten().map(|w| Weakspot {
        bones: w.get("bonenames").and_then(|b| b.as_array()).into_iter().flatten().filter_map(|b| b.as_str().map(str::to_owned)).collect(),
        max_health: f(w, "maxHealth", 0.0),
        health: f(w, "health", 0.0),
        fraction: f(w, "healthFractionOnDestroyed", 0.5),
        damaged_fx: s(w, "damagedParticles"),
        destroyed_fx: s(w, "destroyedParticles"),
        destroyed: false,
    }).collect()
}

/// port: PatrolHelicopter.OnAttacked — `BaseCombatEntity.OnAttacked` (hit notify, `Hurt`), then
/// `WasAttacked`.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    if !crate::combat::state::is_dead(world, e) {
        crate::combat::hurt::do_hit_notify(world, e, info);
    }
    hurt(world, e, info);
    if world.get_entity(e).is_ok() {
        super::with_heli(world, e, |w, h| was_attacked(w, h, info));
    }
}

/// port: PatrolHelicopterAI.WasAttacked — a player initiator (not a scientist) becomes a target.
#[crate::probe::hit]
fn was_attacked(world: &World, h: &mut PatrolHeli, info: &HitInfo) {
    let Some(p) = info.initiator.filter(|&p| world.get::<Player>(p).is_some() && super::targets::live(world, p)) else { return };
    if !crate::deployable::ctx::is(world, p, "ScientistNPC") {
        super::targets::try_add(world, h, p);
    }
}

/// port: PatrolHelicopter.Hurt
#[crate::probe::hit]
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    if crate::plugins::combat_hooks::heli_take_damage(world, e, info) {
        return;
    }
    let critical = info.damage_types.total() >= crate::combat::state::health(world, e);
    if critical {
        crate::combat::hurt::set_health(world, e, 10000.0);
        super::with_heli(world, e, super::death::critical_damage);
    }
    if crate::combat::structure::hurt(world, e, info) == crate::combat::hurt::Outcome::Died {
        super::death::on_died(world, e, info);
        return;
    }
    if critical || world.get::<PatrolHeli>(e).is_none() {
        return;
    }
    let total = info.damage_types.total();
    let attacker = attacker_pos(world, info);
    if let Some(at) = attacker {
        super::with_heli(world, e, |w, h| zone_hit(w, e, h, at, total, None));
    }
    let n = world.get::<PatrolHeli>(e).map_or(0, |h| h.weakspots.len());
    for i in 0..n {
        let bones = world.get::<PatrolHeli>(e).map(|h| h.weakspots[i].bones.clone()).unwrap_or_default();
        let pool = world.resource::<crate::truth::StringPool>();
        let hits = bones.iter().filter(|b| info.hit_bone == pool.get(b)).count();
        for _ in 0..hits {
            weakspot_hurt(world, e, i, total);
            let weak = world.get::<PatrolHeli>(e).map(|h| {
                let w = &h.weakspots[i];
                (body_max_health(world, e), w.fraction, w.max_health)
            });
            if let (Some(at), Some(weak)) = (attacker, weak) {
                super::with_heli(world, e, |w, h| zone_hit(w, e, h, at, total, Some(weak)));
            }
        }
    }
}

/// A BasePlayer initiator's position (`info.Initiator as BasePlayer`).
fn attacker_pos(world: &World, info: &HitInfo) -> Option<PVec3> {
    info.initiator.filter(|&p| world.get::<Player>(p).is_some()).map(|p| crate::entity::bounds::position(world, p).unwrap_or_default())
}

/// port: PatrolHelicopterAI.OtherDamaged — the danger zones; a new no-go zone
/// makes the heli flee (`NoGoZoneAdded`).
/// port: PatrolHelicopterAI.WeakspotDamaged
#[crate::probe::hit]
fn zone_hit(world: &mut World, e: Entity, h: &mut PatrolHeli, at: PVec3, damage: f32, weak: Option<zones::Weak>) {
    if zones::update_danger_zones(world, h, at, damage, weak) {
        flee::no_go_zone_added(world, e, h);
    }
}

/// `MaxHealth()`: the prefab's start health.
fn body_max_health(world: &World, _e: Entity) -> f32 {
    zones::start_health(world)
}

/// port: PatrolHelicopter.weakspot.Hurt — the damaged effect on a random bone of it; destroyed at
/// 0 health (`WeakspotDestroyed`: the destroyed effect, then the body takes `fraction` of its max
/// health as unprotected generic damage).
#[crate::probe::hit]
fn weakspot_hurt(world: &mut World, e: Entity, i: usize, amount: f32) {
    let Some(mut w) = world.get::<PatrolHeli>(e).map(|h| h.weakspots[i].clone()) else { return };
    if w.destroyed {
        return;
    }
    w.health -= amount;
    bone_effect(world, e, &w.damaged_fx, &w.bones, WEAK_FX);
    let destroyed = w.health <= 0.0;
    if destroyed {
        w.health = 0.0;
        w.destroyed = true;
    }
    if let Some(mut h) = world.get_mut::<PatrolHeli>(e) {
        h.weakspots[i] = w.clone();
    }
    if destroyed {
        bone_effect(world, e, &w.destroyed_fx, &w.bones, WEAK_DESTROYED);
        let amount = body_max_health(world, e) * w.fraction;
        let at = crate::entity::bounds::position(world, e).unwrap_or_default();
        let mut info = HitInfo::new_damage(None, e, crate::combat::damage::GENERIC, amount, at, at);
        info.use_protection = false;
        hurt(world, e, &mut info);
    }
}

/// `Effect.server.Run(path, body, StringPool.Get(bonenames[Range(0, n)]), zero, up, broadcast)`
fn bone_effect(world: &mut World, e: Entity, path: &str, bones: &[String], site: &str) {
    let k = crate::rand::range_int(world, site, 0, bones.len() as i32) as usize;
    let bone = world.resource::<crate::truth::StringPool>().get(&bones[k]);
    crate::combat::effects::run_on(world, path, e, bone, PVec3::ZERO, PVec3::UP, 0, 0);
}

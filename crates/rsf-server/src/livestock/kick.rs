//! A pinned livestock attack landing in ours' world: a `herd_state` entry into a
//! `State_ShovingAttack` (`Kick`, `KickBehind`) or `State_AttackWithTracking` (`Headbutt`) schedules
//! its `DoDamage` delay + `AI.defaultInterpolationDelay` later; the next entry cancels it
//! (`OnStateExit`'s `CancelInvoke`). It lands once vanilla's `herd_blow` record for it is due too:
//! the herd's senses aren't run, so that record gives `FindTarget`'s target and, for a puppet victim
//! (its pose is the client-seen track), the victim's server pose; ours' port decides hit or miss.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::clocks::pins::Tick;
use crate::combat::hit::HitInfo;
use crate::entity::Transform;
use crate::entity::player::Player;

/// `AI.defaultInterpolationDelay`.
const INTERPOLATION_DELAY: f32 = 0.1;

/// An attack state's damage fields (truth gen2.json `fsm.<state>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blow {
    pub damage: f32,
    pub damage_type: usize,
    pub delay: f32,
    pub reach: Reach,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    /// `State_ShovingAttack`: `MagnitudeXZ <= hitRange` (`hitAngle` 180: no facing test).
    Shove { hit_range: f32 },
    /// `State_AttackWithTracking`: `Vector3.Distance < radius`.
    Tracking { radius: f32 },
}

#[derive(Debug, Clone, Default)]
pub struct Kicks {
    /// By (prefab id, state `_Name`); `None` until the first entry reads gen2.json.
    blows: Option<HashMap<(u32, String), Blow>>,
    due: Vec<Pending>,
}

#[derive(Debug, Clone)]
struct Pending {
    entered: f32,
    at: f32,
    owner: u64,
    blow: Blow,
}

/// Truth gen2.json's livestock attack states by (prefab id, `_Name`).
pub fn blows(gen2_json: &str) -> HashMap<(u32, String), Blow> {
    let Ok(j) = serde_json::from_str::<Value>(gen2_json) else { return HashMap::new() };
    let prefabs = j.get("prefabs").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut out = HashMap::new();
    for p in prefabs {
        let (Some(id), Some(fsm)) = (p.get("prefabID").and_then(Value::as_u64).and_then(|i| u32::try_from(i).ok()), p.get("fsm").and_then(Value::as_object)) else { continue };
        for s in fsm.values() {
            if let Some(b) = blow(s) {
                out.insert((id, b.0), b.1);
            }
        }
    }
    out
}

fn blow(s: &Value) -> Option<(String, Blow)> {
    let f = |k: &str| s.get(k).and_then(Value::as_f64).map(|v| v as f32);
    let damage_type = crate::truth::fields::damage_type(s.get("DamageType")?.as_str()?)?;
    let b = match (f("hitRange"), f("radius")) {
        // TODO(exact): a shove's facing test (hitAngle < 180; none in 26139947)
        (Some(hit_range), _) if f("hitAngle")? >= 180.0 => Blow { damage: f("Damage")?, damage_type, delay: f("Delay")?, reach: Reach::Shove { hit_range } },
        (None, Some(radius)) => Blow { damage: f("damage")?, damage_type, delay: f("damageDelay")?, reach: Reach::Tracking { radius } },
        _ => return None,
    };
    Some((s.get("_Name")?.as_str()?.to_owned(), b))
}

/// A pinned `herd_state` entry of animal `id`: cancels its pending blow, schedules the new state's.
pub fn on_state(world: &World, k: &mut Kicks, id: u64, tick: &Tick, at: f32) {
    let prefab = crate::entity::id_pins::pinned_entity(world, id).and_then(|e| world.get::<crate::entity::Networkable>(e)).map(|n| n.prefab_id);
    let truth = world.resource::<crate::config::ServerConfig>().truth.join(rsf_ai::motion_curves::FILE);
    k.due.retain(|p| p.owner != id);
    let blows = k.blows.get_or_insert_with(|| std::fs::read_to_string(&truth).map_or_else(|_| HashMap::new(), |t| blows(&t)));
    let (Some(prefab), Some(state)) = (prefab, tick.state.as_deref()) else { return };
    if let Some(&blow) = blows.get(&(prefab, state.to_owned())) {
        k.due.push(Pending { entered: at, at: at + blow.delay + INTERPOLATION_DELAY, owner: id, blow });
    }
}

/// The blows due by game time `now` whose `herd_blow` record is due too; one without a record
/// waits (captures before fix-gen2fsm5 have none: the next entry cancels it).
pub fn land_due(world: &mut World, k: &mut Kicks, recorded: &mut HashMap<String, VecDeque<Tick>>, now: f32) {
    if k.due.is_empty() {
        return;
    }
    let tt = |r: &Tick| r.tt.map_or(f32::NEG_INFINITY, f32::from_bits);
    for p in std::mem::take(&mut k.due) {
        let q = recorded.get_mut(&p.owner.to_string());
        let rec = q.and_then(|q| {
            while q.front().is_some_and(|r| tt(r) < p.entered) {
                q.pop_front();
            }
            q.front().is_some_and(|r| p.at <= now && tt(r) <= now).then(|| q.pop_front()).flatten()
        });
        match rec {
            Some(r) => land(world, &p, &r),
            None => k.due.push(p),
        }
    }
}

fn land(world: &mut World, p: &Pending, r: &Tick) {
    let (Some(owner), Some(target)) = (crate::entity::id_pins::pinned_entity(world, p.owner), r.other.filter(|&t| t != 0)) else { return };
    let Some(t) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(target)).copied() else { return };
    let recorded = r.pos.filter(|_| crate::animal::puppet::is_puppet(world, target)).map(|b| b.map(f32::from_bits));
    let hit = do_damage(world, owner, t, recorded, &p.blow);
    tracing::debug!("herd blow {} → {target}: {}", p.owner, if hit { "hit" } else { "miss" });
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ShovingAttack.DoDamage
/// port: Rust.Ai.Gen2.State_AttackWithTracking.DoDamage
/// `t` = `FindTarget`'s (`herd_blow` `other`), at `victim_pos` when given (a puppet's server pose),
/// else ours'. A tracking attack's visibility test passes (the herd's senses are pinned, not run). A
/// player target is skipped: its hit is a pinned bite (docs/server/ANIMALS.md § Pins).
#[crate::probe::hit]
pub fn do_damage(world: &mut World, owner: Entity, t: Entity, victim_pos: Option<[f32; 3]>, b: &Blow) -> bool {
    if world.get::<Player>(t).is_some() || world.get::<crate::combat::hurt::Combat>(t).is_none() {
        return false;
    }
    let ours = |w: &World, e: Entity| w.get::<Transform>(e).map(|x| [x.position.x, x.position.y, x.position.z]);
    let (Some(me), Some(at)) = (ours(world, owner), victim_pos.or_else(|| ours(world, t))) else { return false };
    let hits = match b.reach {
        Reach::Shove { hit_range } => rsf_ai::math::magnitude_xz(rsf_ai::math::sub(at, me)) <= hit_range,
        Reach::Tracking { radius } => rsf_ai::math::distance(me, at) < radius,
    };
    if hits {
        let p = |x: [f32; 3]| rsf_physics::v3(x[0], x[1], x[2]);
        let mut info = HitInfo::new_damage(Some(owner), t, b.damage_type, b.damage, p(at), p(me));
        crate::melee::on_attacked(world, t, &mut info);
    }
    hits
}

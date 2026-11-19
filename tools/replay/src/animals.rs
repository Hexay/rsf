//! Vanilla's animals in a life, for the server's `rsf.pins` `animals` (rsf_server::animal::pins):
//! each one's poses, the moments its viewers lost it, its animation RPCs, and the bites that
//! landed. Their AI rolls with `UnityEngine.Random` on a navmesh the server lacks.

use std::collections::HashMap;

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{PlayerAttack, PlayerProjectileAttack};
use serde::Serialize;

use crate::plan::{Life, Plan};

#[cfg(test)]
#[path = "animals_tests.rs"]
mod tests;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Step {
    pub t: f64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rpc {
    pub t: f64,
    pub name: u32,
    pub args: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Animal {
    pub uid: u64,
    pub start: Option<Step>,
    pub track: Vec<Step>,
    pub leaves: Vec<f64>,
    pub rpcs: Vec<Rpc>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Bite {
    pub t: f64,
    /// 0: an animal eating the corpse `target` (`probe_bites::eats`).
    pub attacker: u64,
    /// 0: the own player.
    pub target: u64,
    /// With `target` 0 and several replayed players: whose.
    #[serde(skip_serializing_if = "is_zero")]
    pub userid: u64,
    pub damage: f32,
    pub damage_type: usize,
    /// An eat's `vhitPosition` (the corpse's position): finds a corpse spawned in the window,
    /// whose id is ours, not vanilla's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f32; 3]>,
}

#[derive(Debug, Default, Serialize)]
pub struct Animals {
    pub pins: Vec<Animal>,
    pub bites: Vec<Bite>,
}

const AGENTS: &str = "assets/rust.ai/agents/";
/// `DamageType.Bite`.
pub const BITE: usize = 14;
/// `DamageType.Suicide`: `kill` (PointStart = the player itself), whatever animal stands near.
const SUICIDE: usize = 8;
/// `PointStart` is the attacker's position; ours is its last pose seen, which may lag.
const ATTACKER_RANGE: f32 = 3.0;
/// How long after a life's end the replay still collects responses (`fast.rs` / `drive.rs`).
const RESPONSE_TAIL: f64 = 3.0;
/// A `Client_SetJustAttacked` this soon after a client attack on the same entity is that attack's.
const CLIENT_ATTACK_WINDOW: f64 = 1.0;
/// `State_AnimalBite.DoDamage` lands ~0.53 s after its `CL_PlayMontage*` (clip fraction + delay).
const BITE_MONTAGE_WINDOW: f64 = 1.0;
/// `State_AnimalBite.Damage`'s default, for a species the session never bit a mortal player with.
const DEFAULT_BITE_DAMAGE: f32 = 20.0;
/// `DirectionalDamage` and `TakeDamageHit` of one hit go out in the same frame.
const SAME_FRAME: f64 = 0.05;

/// `State_AnimalBite.Damage` (FSM data, not in the truth dump) as vanilla's `HitInfo.Init` probes
/// recorded it on animal targets (botfarm hunt-1, 26139947).
pub fn species_bite(prefab: &str) -> Option<f32> {
    Some(match prefab.rsplit('/').next()? {
        "bear.prefab" => 35.0,
        "wolf2.prefab" => 30.0,
        "panther.prefab" => 60.0,
        "crocodile.prefab" => 40.0,
        _ => return None,
    })
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

/// `TriggerHurtNotChild.OnTick`'s `Effect.server.ImpactEffect`: Flesh on the player at its local
/// `(0, 1, 0)` with no normal.
fn is_trigger_impact(name: &str, fx: &rsf_proto::generated::global::EffectData) -> bool {
    (name.contains("fleshbloodimpact") || name.contains("decal_stab_flesh"))
        && (fx.origin.x, fx.origin.y, fx.origin.z) == (0.0, 1.0, 0.0)
        && (fx.normal.x, fx.normal.y, fx.normal.z) == (0.0, 0.0, 0.0)
}

fn is_animal(path: &str) -> bool {
    path.starts_with(AGENTS) && !path.contains("corpse")
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `DirectionalDamage(Vector3 PointStart, int damageType, int amount)`.
fn directional(args: &[u8]) -> Option<([f32; 3], usize, i32)> {
    let mut r = NetReader::new(args);
    let p = [r.f32().ok()?, r.f32().ok()?, r.f32().ok()?];
    Some((p, r.i32().ok()? as usize, r.i32().ok()?))
}

/// The entity a client `PlayerAttack` / `OnProjectileAttack` hit.
fn hit_id(name: &str, args: &[u8]) -> Option<u64> {
    let r = NetReader::new(args);
    let attack = match name {
        "playerattack" => r.proto::<PlayerAttack>(Limits::rpc()).ok()?.attack,
        "onprojectileattack" => r.proto::<PlayerProjectileAttack>(Limits::rpc()).ok()?.player_attack?.attack,
        _ => None,
    };
    attack.map(|a| a.hit_id.0).filter(|&h| h != 0)
}

#[derive(Default)]
struct Seen {
    prefab: u32,
    pos: [f32; 3],
    group: u32,
    observed: bool,
    killed: bool,
}

/// The nearest animal in sight other than `not` within `range` of `p`, by last pose seen.
fn nearest(seen: &HashMap<u64, Seen>, p: [f32; 3], not: u64, range: f32) -> Option<u64> {
    seen.iter()
        .filter(|&(&u, s)| u != not && s.observed && dist(s.pos, p) <= range)
        .min_by(|a, b| dist(a.1.pos, p).total_cmp(&dist(b.1.pos, p)).then(a.0.cmp(b.0)))
        .map(|(&u, _)| u)
}

pub fn animals(plan: &Plan, life: &Life, names: &Names) -> Animals {
    let own = plan.session.own_id;
    let t0 = life.finish_loading;
    // The join's snapshots share FinishLoading's timestamp: at `t0` is still the start. The
    // life's last frame (its wounding bite) is in; poses and RPCs run on through the replay's
    // response tail.
    let in_life = |t: f64| t > t0 && t <= life.end + RESPONSE_TAIL;
    let bite_in_life = |t: f64| t > t0 && t <= life.end;
    let mut seen: HashMap<u64, Seen> = HashMap::new();
    let mut out: HashMap<u64, Animal> = HashMap::new();
    let mut bite_damage: HashMap<u32, (f32, usize)> = HashMap::new();
    let mut player_bites = Vec::new();
    let mut jumps = Vec::new();
    let mut client_attacked: HashMap<u64, f64> = HashMap::new();
    // A hurt's own `DirectionalDamage`, or metabolism damage's `UpdateMetabolism` (hunt-13 s31: cold).
    let mut last_explained = f64::NEG_INFINITY;
    let mut last_montage: Option<(f64, u64)> = None;
    let mut immortal_bites = Vec::new();
    let mut trigger_hits: Vec<f64> = Vec::new();
    for p in &plan.session.packets {
        let Some(packet) = &p.packet else { continue };
        if p.dir == Direction::ClientToServer {
            if let Packet::RpcMessage(r) = packet
                && let Some(hit) = hit_id(&names.get(r.name_id), &r.args)
            {
                client_attacked.insert(hit, p.t);
            }
            continue;
        }
        let mut observe = |uid: u64, pos: [f32; 3], rot: [f32; 3], group: Option<u32>, seen: &mut HashMap<u64, Seen>| {
            let s = seen.entry(uid).or_default();
            s.pos = pos;
            s.observed = true;
            if let Some(g) = group {
                s.group = g;
            }
            let a = out.entry(uid).or_insert_with(|| Animal { uid, ..Default::default() });
            let step = Step { t: p.t - t0, pos, rot, group };
            if p.t <= t0 {
                a.start = Some(Step { group: Some(s.group), ..step });
            } else if in_life(p.t) {
                a.track.push(step);
            }
        };
        match packet {
            Packet::Entities(e) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                if !is_animal(&names.get(n.prefab_id)) {
                    continue;
                }
                seen.entry(n.uid.0).or_default().prefab = n.prefab_id;
                observe(n.uid.0, [b.pos.x, b.pos.y, b.pos.z], [b.rot.x, b.rot.y, b.rot.z], Some(n.group), &mut seen);
            }
            Packet::EntityPosition(e) if seen.contains_key(&e.id) => {
                let (q, r) = (&e.position, &e.rotation);
                observe(e.id, [q.x, q.y, q.z], [r.x, r.y, r.z], None, &mut seen);
            }
            Packet::EntityDestroy(d) => {
                let Some(s) = seen.get_mut(&d.id).filter(|s| !s.killed) else { continue };
                s.observed = false;
                // A gib and its mode-0 follow-up are a kill (`entid kill`, replayed), not a leave.
                s.killed = d.mode != rsf_net::DestroyMode::NONE;
                if let Some(a) = out.get_mut(&d.id) {
                    if p.t <= t0 {
                        a.start = None;
                    } else if in_life(p.t) && !s.killed {
                        a.leaves.push(p.t - t0);
                    }
                }
            }
            Packet::GroupLeave(g) => {
                for (uid, s) in seen.iter_mut().filter(|(_, s)| s.group == g.0 && s.observed) {
                    s.observed = false;
                    if p.t <= t0
                        && let Some(a) = out.get_mut(uid)
                    {
                        a.start = None;
                    }
                }
            }
            Packet::Effect(fx) if Some(fx.0.entity.0) == own && is_trigger_impact(&names.get(fx.0.pooledstringid), &fx.0) => {
                trigger_hits.push(p.t);
            }
            Packet::RpcMessage(r) => {
                let name = names.get(r.name_id);
                if name.starts_with("cl_") && seen.contains_key(&r.entity) {
                    if name.starts_with("cl_playmontage") {
                        last_montage = Some((p.t, r.entity));
                    }
                    if let Some(a) = out.get_mut(&r.entity).filter(|_| in_life(p.t)) {
                        let args = r.args.iter().map(|b| format!("{b:02x}")).collect();
                        a.rpcs.push(Rpc { t: p.t - t0, name: r.name_id, args });
                    }
                } else if name == "takedamagehit"
                    && Some(r.entity) == own
                    && p.t - last_explained > SAME_FRAME
                    && bite_in_life(p.t)
                    && let Some((_, attacker)) = last_montage.filter(|&(t, _)| p.t - t <= BITE_MONTAGE_WINDOW)
                {
                    // An immortal (god) player's Hurt returns before DirectionalDamage; OnAttacked
                    // still sends TakeDamageHit, right after the biter's montage.
                    immortal_bites.push((p.t, attacker));
                } else if (name == "directionaldamage" || name == "updatemetabolism") && Some(r.entity) == own {
                    last_explained = p.t;
                    let Some((at, kind, amount)) = directional(&r.args).filter(|_| name == "directionaldamage") else { continue };
                    let Some(attacker) = nearest(&seen, at, 0, ATTACKER_RANGE).filter(|_| kind != SUICIDE) else { continue };
                    player_bites.push((p.t, attacker, amount as f32, kind));
                } else if name == "client_setjustattacked"
                    && bite_in_life(p.t)
                    && client_attacked.get(&r.entity).is_none_or(|&t| p.t - t > CLIENT_ATTACK_WINDOW)
                    && let Some(s) = seen.get(&r.entity)
                    && let Some(attacker) = nearest(&seen, s.pos, r.entity, ATTACKER_RANGE + 1.0)
                {
                    jumps.push((p.t - t0, r.entity, attacker));
                }
            }
            _ => {}
        }
    }
    // A hurt trigger's hit (siege weapons' `TriggerHurtNotChild`) plays its impact on the player in
    // the same frame; it is no bite even with an animal nearby.
    let triggered = |t: f64| trigger_hits.iter().any(|&h| (h - t).abs() <= SAME_FRAME);
    let mut bites = Vec::new();
    for (t, attacker, damage, damage_type) in player_bites.into_iter().filter(|b| !triggered(b.0)) {
        bite_damage.entry(seen[&attacker].prefab).or_insert((damage, damage_type));
        if bite_in_life(t) {
            bites.push(Bite { t: t - t0, attacker, target: 0, userid: 0, damage, damage_type, pos: None });
        }
    }
    for (t, attacker) in immortal_bites.into_iter().filter(|b| !triggered(b.0)) {
        let t = t - t0;
        let (damage, damage_type) = bite_damage
            .get(&seen[&attacker].prefab)
            .copied()
            .unwrap_or((DEFAULT_BITE_DAMAGE, BITE));
        bites.push(Bite { t, attacker, target: 0, userid: 0, damage, damage_type, pos: None });
    }
    for (t, target, attacker) in jumps {
        let prefab = seen[&attacker].prefab;
        let (damage, damage_type) = species_bite(&names.get(prefab))
            .map(|d| (d, BITE))
            .or_else(|| bite_damage.get(&prefab).copied())
            .unwrap_or((0.0, BITE));
        if damage > 0.0 {
            bites.push(Bite { t, attacker, target, userid: 0, damage, damage_type, pos: None });
        }
    }
    bites.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut pins: Vec<Animal> = out.into_values().collect();
    pins.sort_by_key(|a| a.uid);
    Animals { pins, bites }
}

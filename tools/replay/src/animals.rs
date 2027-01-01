//! Vanilla's animals in a life, for the server's `rsf.pins` `animals` (rsf_server::animal::pins):
//! each one's poses, the moments its viewers lost it, its animation RPCs, and the bites that
//! landed. Their AI rolls with `UnityEngine.Random` on a navmesh the server lacks.

use std::collections::HashMap;

use capdiff::names::Names;
use capdiff::session::Pkt;
use rsf_net::{Direction, NetReader, Packet, TickStream};
use serde::Serialize;

use crate::bite_evidence::{Evidence, OwnHits, hit_id};
use crate::plan::{Life, Plan};
use crate::regroups::{self, Regroup};

#[path = "animals_classify.rs"]
mod classify;
use classify::{BITE_MONTAGE_WINDOW, IMMORTAL_BITE_REACH, bites_without_montage, is_explosion, is_flesh_impact};
pub use classify::species_bite;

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
    /// A snapshot's recipient (userid; 0 unknown, or an `EntityPosition`).
    #[serde(skip_serializing_if = "is_zero")]
    pub viewer: u64,
    /// A snapshot vanilla sent from its network cache (`is_cached`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cached: bool,
    /// Its viewer's join snapshot (`multi_pins::mark_join_snapshots`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub join: bool,
    /// A snapshot's send frame `Time.time` (`Pkt::send_time`): ours delivers it on that frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tt: Option<f32>,
    /// A snapshot's `NPCTargetState` (`LookDirection`, `DesiredSwimDepth`): a puppet has no brain
    /// to compute them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swim: Option<f32>,
    /// A snapshot's `BaseEntity.flags`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<i32>,
}

impl Step {
    /// An `EntityPosition` pose (no viewer: `SendNetworkUpdate_Position` reaches every subscriber).
    pub fn position(t: f64, pos: [f32; 3], rot: [f32; 3]) -> Step {
        Step { t, pos, rot, group: None, viewer: 0, cached: false, join: false, tt: None, look: None, swim: None, flags: None }
    }

    /// A snapshot pose `p` delivered (`users`: `capdiff::session::users`).
    pub fn snapshot(t: f64, e: &rsf_net::Entities, p: &Pkt, users: &HashMap<u64, u64>) -> Option<Step> {
        let (n, b) = (e.entity.base_networkable.as_ref()?, e.entity.base_entity.as_deref()?);
        let target = e.entity.npc_target_state.as_deref();
        Some(Step {
            look: target.map(|s| [s.look_direction.x, s.look_direction.y, s.look_direction.z]),
            swim: target.map(|s| s.desired_swim_depth),
            flags: Some(b.flags),
            t,
            pos: [b.pos.x, b.pos.y, b.pos.z],
            rot: [b.rot.x, b.rot.y, b.rot.z],
            group: Some(n.group),
            viewer: users.get(&p.conn).copied().unwrap_or(0),
            cached: is_cached(e),
            join: false,
            tt: p.send_time,
        })
    }
}

/// A snapshot vanilla sent from its network cache (`num` uint.MaxValue): BasePlayer.SendEntitySnapshots
/// sends a chain none of whose pairs `NeedsSerialization` unordered. The cache was valid, so no
/// `SendNetworkUpdate` (whose `InvalidateNetworkCache` drops it) ran since its last serialization.
pub fn is_cached(e: &rsf_net::Entities) -> bool {
    e.num == rsf_net::UNORDERED
}

#[derive(Debug, Clone, Serialize)]
pub struct Rpc {
    pub t: f64,
    pub name: u32,
    pub args: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tt: Option<f32>,
}

#[derive(Debug, Default, Serialize)]
pub struct Animal {
    pub uid: u64,
    pub start: Option<Step>,
    pub track: Vec<Step>,
    pub leaves: Vec<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub regroups: Vec<Regroup>,
    /// Its group switches before its first sighting, each sent to nobody.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unseen: Vec<Regroup>,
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
    /// A player bite's: the victim's position, the fallback when `victim` isn't ours'.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f32; 3]>,
    /// With `target` 0: the victim's net id in vanilla (probe `HitInfo.Init` target); 0 unknown.
    #[serde(skip_serializing_if = "is_zero")]
    pub victim: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct Animals {
    pub pins: Vec<Animal>,
    pub bites: Vec<Bite>,
}

const AGENTS: &str = "assets/rust.ai/agents/";
/// `DamageType.Bite`.
pub const BITE: usize = 14;
/// `DamageType.Blunt`: livestock's headbutt.
const BLUNT: usize = 11;
/// What an animal's attack deals (`State_AnimalBite.DamageType`, out/truth gen2.json: Bite, Blunt).
/// Any other DirectionalDamage near an animal is someone else's (a player's spear Stab, a
/// flamethrower's Heat, `kill`'s Suicide), already replayed: pinning it as a bite lands it twice.
const ANIMAL_DAMAGE: [usize; 2] = [BITE, BLUNT];
/// `PointStart` is the attacker's position; ours is its last pose seen, which may lag.
const ATTACKER_RANGE: f32 = 3.0;
/// How long after a life's end the replay still collects responses (`fast.rs` / `drive.rs`).
const RESPONSE_TAIL: f64 = 3.0;
/// A `Client_SetJustAttacked` this soon after a client attack on the same entity is that attack's.
const CLIENT_ATTACK_WINDOW: f64 = 1.0;
/// `State_AnimalBite.Damage`'s default, for a species the session never bit a mortal player with.
const DEFAULT_BITE_DAMAGE: f32 = 20.0;
/// `DirectionalDamage` and `TakeDamageHit` of one hit go out in the same frame.
pub const SAME_FRAME: f64 = 0.05;

fn is_zero(v: &u64) -> bool {
    *v == 0
}

fn is_animal(path: &str) -> bool {
    path.starts_with(AGENTS) && !path.contains("corpse")
}

pub fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `DirectionalDamage(Vector3 PointStart, int damageType, int amount)`.
fn directional(args: &[u8]) -> Option<([f32; 3], usize, i32)> {
    let mut r = NetReader::new(args);
    let p = [r.f32().ok()?, r.f32().ok()?, r.f32().ok()?];
    Some((p, r.i32().ok()? as usize, r.i32().ok()?))
}

/// `CLIENT_FireGun(bool isCoax, Vector3 targetPos)`'s end: the blocking hit's point.
fn gun_end(args: &[u8]) -> Option<[f32; 3]> {
    let mut r = NetReader::new(args);
    r.bool().ok()?;
    Some([r.f32().ok()?, r.f32().ok()?, r.f32().ok()?])
}

#[derive(Default)]
struct Seen {
    prefab: u32,
    pos: [f32; 3],
    group: u32,
    observed: bool,
    killed: bool,
    destroyed_at: f64,
}

/// The nearest animal in sight other than `not` within `range` of `p`, by last pose seen.
fn nearest(seen: &HashMap<u64, Seen>, p: [f32; 3], not: u64, range: f32) -> Option<u64> {
    seen.iter()
        .filter(|&(&u, s)| u != not && s.observed && dist(s.pos, p) <= range)
        .min_by(|a, b| dist(a.1.pos, p).total_cmp(&dist(b.1.pos, p)).then(a.0.cmp(b.0)))
        .map(|(&u, _)| u)
}

/// A god player's bite: the nearest montage-less biter (wolf) within reach of the player's last
/// tick, else the last montage's animal. Other animals in reach are no biters (social-relationships-s2:
/// a calf), and a far montage still stands alone (deaths-npchits-s14 51.2 s: a real bite).
fn immortal_biter(seen: &HashMap<u64, Seen>, names: &Names, montage: Option<(f64, u64)>, own: Option<[f32; 3]>) -> Option<u64> {
    let wolf = own.and_then(|own| {
        seen.iter()
            .filter(|(_, s)| s.observed && bites_without_montage(&names.get(s.prefab)) && dist(s.pos, own) <= IMMORTAL_BITE_REACH)
            .min_by(|a, b| dist(a.1.pos, own).total_cmp(&dist(b.1.pos, own)).then(a.0.cmp(b.0)))
            .map(|(&u, _)| u)
    });
    wolf.or(montage.map(|m| m.1))
}

pub fn animals(plan: &Plan, life: &Life, names: &Names, evidence: &Evidence) -> Animals {
    let own = plan.session.own_id;
    let mut client_hits = evidence.on(own, plan.session.start);
    let t0 = life.finish_loading;
    // The join's snapshots share FinishLoading's timestamp: at `t0` is still the start. The
    // life's last frame (its wounding bite) is in; poses and RPCs run on through the replay's
    // response tail.
    let in_life = |t: f64| t > t0 && t <= life.end + RESPONSE_TAIL;
    let bite_in_life = |t: f64| t > t0 && t <= life.end;
    let mut seen: HashMap<u64, Seen> = HashMap::new();
    let mut out: HashMap<u64, Animal> = HashMap::new();
    let mut unseen: HashMap<u64, Vec<Regroup>> = HashMap::new();
    let mut bite_damage: HashMap<u32, (f32, usize)> = HashMap::new();
    let mut player_bites = Vec::new();
    let mut sleeper_bites = Vec::new();
    let mut jumps = Vec::new();
    let mut client_attacked: HashMap<u64, f64> = HashMap::new();
    // A hurt's own `DirectionalDamage`, or metabolism damage's `UpdateMetabolism` (hunt-13 s31: cold).
    let mut last_explained = f64::NEG_INFINITY;
    let mut last_directional = f64::NEG_INFINITY;
    let mut last_montage: Option<(f64, u64)> = None;
    let mut immortal_bites = Vec::new();
    let mut trigger_hits: Vec<f64> = Vec::new();
    let mut own_hits = OwnHits::default();
    let users = capdiff::session::users(&plan.session.packets);
    let mut ticks = TickStream::default();
    let mut own_pos: Option<[f32; 3]> = None;
    for p in &plan.session.packets {
        let Some(packet) = p.packet()else { continue };
        if p.dir == Direction::ClientToServer {
            if let Packet::Tick(body) = packet {
                let mut raw = vec![rsf_net::MessageType::Tick.wire()];
                raw.extend_from_slice(body);
                if let Ok(t) = ticks.decode(&raw) {
                    own_pos = Some([t.position.x, t.position.y, t.position.z]);
                }
            } else if let Packet::RpcMessage(r) = packet
                && let Some(hit) = hit_id(&names.get(r.name_id), &r.args)
            {
                client_attacked.insert(hit, p.t);
            }
            continue;
        }
        let mut observe = |uid: u64, step: Step, seen: &mut HashMap<u64, Seen>| {
            let s = seen.entry(uid).or_default();
            s.pos = step.pos;
            s.observed = true;
            if let Some(g) = step.group {
                s.group = g;
            }
            let a = out.entry(uid).or_insert_with(|| Animal { uid, ..Default::default() });
            if p.t <= t0 {
                a.start = Some(Step { group: Some(s.group), ..step });
            } else if in_life(p.t) {
                a.track.push(step);
            }
        };
        match packet {
            Packet::Entities(e) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                if !is_animal(&names.get(n.prefab_id)) {
                    continue;
                }
                let Some(step) = Step::snapshot(p.t - t0, e, p, &users) else { continue };
                seen.entry(n.uid.0).or_default().prefab = n.prefab_id;
                observe(n.uid.0, step, &mut seen);
            }
            Packet::EntityPosition(e) if seen.contains_key(&e.id) => {
                let (q, r) = (&e.position, &e.rotation);
                observe(e.id, Step::position(p.t - t0, [q.x, q.y, q.z], [r.x, r.y, r.z]), &mut seen);
            }
            Packet::EntityDestroy(d) => {
                let Some(s) = seen.get_mut(&d.id).filter(|s| !s.killed) else { continue };
                // A Kill sends a pair (TerminateOnClient, then OnNetworkSubscribersLeave's mode 0),
                // a group switch one; a gib's mode marks a kill on its own (`entid kill`, replayed).
                let pair = !s.observed && p.t - s.destroyed_at < SAME_FRAME;
                s.observed = false;
                s.killed = d.mode != rsf_net::DestroyMode::NONE || pair;
                s.destroyed_at = p.t;
                if let Some(a) = out.get_mut(&d.id) {
                    if pair {
                        a.leaves.pop_if(|t| *t + t0 + SAME_FRAME > p.t);
                    }
                    if p.t <= t0 {
                        a.start = None;
                    } else if in_life(p.t) && !s.killed {
                        a.leaves.push(p.t - t0);
                    }
                }
            }
            Packet::GroupChange(g) if in_life(p.t) => match out.get_mut(&g.id) {
                Some(a) => regroups::push(&mut a.regroups, p.t - t0, g.group),
                None if p.unheard && p.conn == 0 => regroups::push(unseen.entry(g.id).or_default(), p.t - t0, g.group),
                None => {}
            },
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
            Packet::Effect(fx) if Some(fx.0.entity.0) == own && is_flesh_impact(&names.get(fx.0.pooledstringid)) => own_hits.impact(p.t),
            Packet::Effect(fx) if is_explosion(&names.get(fx.0.pooledstringid)) => trigger_hits.push(p.t),
            Packet::RpcMessage(r) => {
                let name = names.get(r.name_id);
                if name == "client_firegun" && gun_end(&r.args).zip(own_pos).is_some_and(|(end, own)| dist(end, own) <= ATTACKER_RANGE) {
                    trigger_hits.push(p.t);
                } else if name.starts_with("cl_") && seen.contains_key(&r.entity) {
                    if name.starts_with("cl_playmontage") {
                        last_montage = Some((p.t, r.entity));
                    }
                    if let Some(a) = out.get_mut(&r.entity).filter(|_| in_life(p.t)) {
                        let args = r.args.iter().map(|b| format!("{b:02x}")).collect();
                        a.rpcs.push(Rpc { t: p.t - t0, name: r.name_id, args, tt: p.send_time });
                    }
                } else if name == "takedamagehit" && Some(r.entity) == own {
                    let hit = own_hits.hit(p.t);
                    let named = evidence.biter(own, plan.session.start + p.t).filter(|a| seen.contains_key(a));
                    let explained = if named.is_some() { last_directional } else { last_explained };
                    if !client_hits.take(p.t)
                        && !evidence.probed
                        && p.t - explained > SAME_FRAME
                        && bite_in_life(p.t)
                        && let Some(attacker) =
                            named.or_else(|| immortal_biter(&seen, names, last_montage.filter(|&(t, _)| p.t - t <= BITE_MONTAGE_WINDOW), own_pos))
                    {
                        // An immortal (god) player's Hurt returns before DirectionalDamage; OnAttacked
                        // still sends TakeDamageHit, right after the biter's montage.
                        immortal_bites.push((p.t, attacker, hit));
                    }
                } else if name == "directionaldamage" && p.unheard && own != Some(r.entity) {
                    // a sleeper's: sent to its player's connection, which is gone (`multi_pins` names the player)
                    if let Some((at, kind, amount)) = directional(&r.args).filter(|d| ANIMAL_DAMAGE.contains(&d.1) && bite_in_life(p.t))
                        && let Some(attacker) = nearest(&seen, at, 0, ATTACKER_RANGE)
                    {
                        sleeper_bites.push(Bite { t: p.t - t0, attacker, target: r.entity, userid: 0, damage: amount as f32, damage_type: kind, pos: None, victim: r.entity });
                    }
                } else if (name == "directionaldamage" || name == "updatemetabolism") && Some(r.entity) == own {
                    last_explained = p.t;
                    if name == "directionaldamage" {
                        last_directional = p.t;
                    }
                    let Some((at, kind, amount)) = directional(&r.args).filter(|_| name == "directionaldamage") else { continue };
                    let unseen = || evidence.animal_at(plan.session.start + p.t, at, ATTACKER_RANGE).filter(|_| kind == BITE);
                    let Some(attacker) = nearest(&seen, at, 0, ATTACKER_RANGE).or_else(unseen).filter(|_| ANIMAL_DAMAGE.contains(&kind)) else { continue };
                    player_bites.push((p.t, attacker, amount as f32, kind, own_hits.next()));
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
    // An explosion plays its effect in the hit's frame, a Bradley's gun its `CLIENT_FireGun` ending at
    // the player (r30), any other hit but an animal's an impact: no bite even with an animal nearby.
    let triggered = |t: f64, hit: usize| own_hits.impacted(hit) || trigger_hits.iter().any(|&h| (h - t).abs() <= SAME_FRAME);
    let mut bites: Vec<Bite> = sleeper_bites;
    for (t, attacker, damage, damage_type, _) in player_bites.into_iter().filter(|b| !triggered(b.0, b.4)) {
        if let Some(s) = seen.get(&attacker) {
            bite_damage.entry(s.prefab).or_insert((damage, damage_type));
        }
        if bite_in_life(t) {
            bites.push(Bite { t: t - t0, attacker, target: 0, userid: 0, damage, damage_type, pos: None, victim: 0 });
        }
    }
    for (t, attacker, _) in immortal_bites.into_iter().filter(|b| !triggered(b.0, b.2)) {
        let t = t - t0;
        let (damage, damage_type) = bite_damage
            .get(&seen[&attacker].prefab)
            .copied()
            .unwrap_or((DEFAULT_BITE_DAMAGE, BITE));
        bites.push(Bite { t, attacker, target: 0, userid: 0, damage, damage_type, pos: None, victim: 0 });
    }
    for (t, target, attacker) in jumps {
        let prefab = seen[&attacker].prefab;
        let (damage, damage_type) = species_bite(&names.get(prefab))
            .map(|d| (d, BITE))
            .or_else(|| bite_damage.get(&prefab).copied())
            .unwrap_or((0.0, BITE));
        if damage > 0.0 {
            bites.push(Bite { t, attacker, target, userid: 0, damage, damage_type, pos: None, victim: 0 });
        }
    }
    bites.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut pins: Vec<Animal> = out.into_values().collect();
    pins.iter_mut().for_each(|a| {
        a.leaves.retain(|&t| !regroups::switched(&a.regroups, t));
        a.unseen = unseen.remove(&a.uid).unwrap_or_default();
    });
    pins.sort_by_key(|a| a.uid);
    Animals { pins, bites }
}

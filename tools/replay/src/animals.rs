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
    pub attacker: u64,
    /// 0: the own player.
    pub target: u64,
    pub damage: f32,
    pub damage_type: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Animals {
    pub pins: Vec<Animal>,
    pub bites: Vec<Bite>,
}

const AGENTS: &str = "assets/rust.ai/agents/";
/// `DamageType.Bite`.
const BITE: usize = 14;
/// `PointStart` is the attacker's position; ours is its last pose seen, which may lag.
const ATTACKER_RANGE: f32 = 3.0;
/// How long after a life's end the replay still collects responses (`fast.rs` / `drive.rs`).
const RESPONSE_TAIL: f64 = 3.0;
/// A `Client_SetJustAttacked` this soon after a client attack on the same entity is that attack's.
const CLIENT_ATTACK_WINDOW: f64 = 1.0;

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
}

/// The nearest animal in sight other than `not` within `range` of `p`, by last pose seen.
fn nearest(seen: &HashMap<u64, Seen>, p: [f32; 3], not: u64, range: f32) -> Option<u64> {
    seen.iter()
        .filter(|&(&u, s)| u != not && s.observed && dist(s.pos, p) <= range)
        .min_by(|a, b| dist(a.1.pos, p).total_cmp(&dist(b.1.pos, p)))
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
                let Some(s) = seen.get_mut(&d.id) else { continue };
                s.observed = false;
                if let Some(a) = out.get_mut(&d.id) {
                    if p.t <= t0 {
                        a.start = None;
                    } else if in_life(p.t) {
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
            Packet::RpcMessage(r) => {
                let name = names.get(r.name_id);
                if name.starts_with("cl_") && seen.contains_key(&r.entity) {
                    if let Some(a) = out.get_mut(&r.entity).filter(|_| in_life(p.t)) {
                        let args = r.args.iter().map(|b| format!("{b:02x}")).collect();
                        a.rpcs.push(Rpc { t: p.t - t0, name: r.name_id, args });
                    }
                } else if name == "directionaldamage" && Some(r.entity) == own {
                    let Some((at, kind, amount)) = directional(&r.args) else { continue };
                    let Some(attacker) = nearest(&seen, at, 0, ATTACKER_RANGE) else { continue };
                    let prefab = seen[&attacker].prefab;
                    bite_damage.entry(prefab).or_insert((amount as f32, kind));
                    if bite_in_life(p.t) {
                        player_bites.push(Bite { t: p.t - t0, attacker, target: 0, damage: amount as f32, damage_type: kind });
                    }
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
    let mut bites = player_bites;
    for (t, target, attacker) in jumps {
        let (damage, damage_type) = bite_damage.get(&seen[&attacker].prefab).copied().unwrap_or((0.0, BITE));
        if damage > 0.0 {
            bites.push(Bite { t, attacker, target, damage, damage_type });
        }
    }
    bites.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut pins: Vec<Animal> = out.into_values().collect();
    pins.sort_by_key(|a| a.uid);
    Animals { pins, bites }
}

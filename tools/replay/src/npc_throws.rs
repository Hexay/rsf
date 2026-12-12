//! Grenades the recording's NPCs threw (`ThrownWeapon.ServerThrow` from their AI), for the
//! server's `rsf.pins` `npc_throws` (rsf_server::npc::throws): the deployed prefab, where it
//! spawned, its flight as vanilla sent it, and when it went off. A throw is a grenade's first
//! snapshot within `REACH` of a pinned NPC with no client throw just before it.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{DestroyMode, Direction, Packet};
use serde::Serialize;

use crate::animals::Step;
use crate::npcs::Npc;
use crate::plan::{Life, Plan};

#[derive(Debug, Serialize)]
pub struct Throw {
    pub t: f64,
    pub uid: u64,
    pub prefab: u32,
    /// The NPC's uid.
    pub thrower: u64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// Its first snapshot's network group.
    pub group: u32,
    pub track: Vec<Step>,
    /// Its `Kill(Gib)` (the explosion), when vanilla's stream has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boom: Option<f64>,
}

/// How far from the NPC's last pose (m) the grenade appears: `eyes.position`.
const REACH: f32 = 3.0;
/// A client `DoThrow`/`DoDrop` this soon before (s) makes it a player's.
const CLIENT_THROW: f64 = 1.0;

fn is_grenade(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or("");
    file.starts_with("grenade.") && file.ends_with(".deployed.prefab")
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn throws(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names, npcs: &[Npc]) -> Vec<Throw> {
    let t0 = life.finish_loading;
    let mut pose: HashMap<u64, [f32; 3]> = npcs
        .iter()
        .filter(|n| n.parent == 0)
        .map(|n| (n.uid, n.start.as_ref().map_or([f32::INFINITY; 3], |s| s.pos)))
        .collect();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut out: Vec<Throw> = Vec::new();
    let mut last_client_throw = f64::NEG_INFINITY;
    for p in &plan.session.packets {
        if p.t > life.end {
            break;
        }
        match &p.packet {
            Some(Packet::RpcMessage(r)) if p.dir == Direction::ClientToServer => {
                if matches!(names.get(r.name_id).as_str(), "dothrow" | "dodrop") {
                    last_client_throw = p.t;
                }
            }
            Some(Packet::Entities(e)) if p.dir == Direction::ServerToClient => {
                let e = &e.entity;
                let (Some(n), Some(b)) = (&e.base_networkable, e.base_entity.as_deref()) else { continue };
                let uid = n.uid.0;
                let at = [b.pos.x, b.pos.y, b.pos.z];
                if let Some(q) = pose.get_mut(&uid) {
                    *q = at;
                    continue;
                }
                if let Some(t) = out.iter_mut().find(|t| t.uid == uid) {
                    t.track.push(Step { t: p.t - t0, pos: at, rot: [b.rot.x, b.rot.y, b.rot.z], group: Some(n.group), alert: None });
                    continue;
                }
                if !seen.insert(uid) || saved.contains(&uid) || e.parent.is_some() || p.t <= t0 || !is_grenade(&names.get(n.prefab_id)) {
                    continue;
                }
                if p.t - last_client_throw <= CLIENT_THROW {
                    continue;
                }
                let thrower = pose.iter().filter(|(_, q)| dist(**q, at) <= REACH).min_by(|a, b| dist(*a.1, at).total_cmp(&dist(*b.1, at)));
                if let Some((&thrower, _)) = thrower {
                    let rot = [b.rot.x, b.rot.y, b.rot.z];
                    let group = n.group;
                    out.push(Throw { t: p.t - t0, uid, prefab: n.prefab_id, thrower, pos: at, rot, group, track: Vec::new(), boom: None });
                }
            }
            Some(Packet::EntityPosition(e)) => {
                let at = [e.position.x, e.position.y, e.position.z];
                if let Some(q) = pose.get_mut(&e.id) {
                    *q = at;
                } else if let Some(t) = out.iter_mut().find(|t| t.uid == e.id && t.boom.is_none()) {
                    let r = &e.rotation;
                    t.track.push(Step { t: p.t - t0, pos: at, rot: [r.x, r.y, r.z], group: None, alert: None });
                }
            }
            Some(Packet::EntityDestroy(d)) if d.mode == DestroyMode::GIB => {
                if let Some(t) = out.iter_mut().find(|t| t.uid == d.id && t.boom.is_none()) {
                    t.boom = Some(p.t - t0);
                }
            }
            _ => {}
        }
    }
    out
}
